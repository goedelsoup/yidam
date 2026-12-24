# THROWAWAY — phase 0 of RFC-0098 (#2638). Not for merging.
#
# Runs the three baseline arms over a corpus's `.yidam/bench/questions.yml`:
#
#   A  `askQuestion` as shipped: the top five index rows by cosine, and its prompt.
#   B  the same model given the evidence object of RFC-0098 §1.
#   C  arm B's answer with the checker of §2 applied: a failed check is a refusal.
#
# Usage:
#   ruby phase0_arms.rb --root <corpus> --yidam <binary> --rows <phase0_rows binary> \
#        --out <dir> [--model llama3.2:1b] [--endpoint http://127.0.0.1:11434] \
#        [--only id,id] [--limit n] [--budget 1500] [--k 5] [--free-text]
#
# Arm B's answer is held to the answer format of §2.1 by constrained decoding: the endpoint is
# given a JSON schema whose handles are the object's own. `--free-text` asks in prose instead
# and parses `[eN]` from each line, which a 1B model does not keep to.
#
# Reads the corpus through the yidam CLI and writes only under --out.

require 'json'
require 'yaml'
require 'net/http'
require 'digest'
require 'open3'
require 'fileutils'
require 'optparse'

OPT = { model: 'llama3.2:1b', endpoint: 'http://127.0.0.1:11434', budget: 1500, k: 5,
        num_ctx: 8192, num_predict: 512, free_text: false }
OptionParser.new do |o|
  o.on('--root DIR') { |v| OPT[:root] = File.expand_path(v) }
  o.on('--yidam BIN') { |v| OPT[:yidam] = v }
  o.on('--rows BIN') { |v| OPT[:rows] = v }
  o.on('--out DIR') { |v| OPT[:out] = File.expand_path(v) }
  o.on('--model NAME') { |v| OPT[:model] = v }
  o.on('--endpoint URL') { |v| OPT[:endpoint] = v }
  o.on('--only IDS') { |v| OPT[:only] = v.split(',') }
  o.on('--limit N', Integer) { |v| OPT[:limit] = v }
  o.on('--budget TOKENS', Integer) { |v| OPT[:budget] = v }
  o.on('--k N', Integer) { |v| OPT[:k] = v }
  o.on('--free-text') { OPT[:free_text] = true }
end.parse!
%i[root yidam rows out].each { |k| abort "missing --#{k}" unless OPT[k] }

# ── the corpus, through the CLI ─────────────────────────────────────────────────────────

def yidam(*args)
  out, err, status = Open3.capture3(OPT[:yidam], *args, '--root', OPT[:root], '--format', 'json')
  # `retrieve` and `covers` exit nonzero on a rejection and still print their report.
  JSON.parse(out)
rescue JSON::ParserError
  abort "yidam #{args.join(' ')} gave no JSON (#{status}): #{err[0, 300]}"
end

def git_head
  Open3.capture2('git', '-C', OPT[:root], 'rev-parse', 'HEAD').first.strip
end

# Every committed computed signal, by the node it is recorded for.
def computed_values
  @computed_values ||= begin
    by_node = Hash.new { |h, k| h[k] = [] }
    Dir[File.join(OPT[:root], '.yidam/computed/*.yml')].sort.each do |file|
      doc = YAML.safe_load(File.read(file), permitted_classes: [Date, Time]) rescue next
      (doc.is_a?(Hash) ? doc['signals'] : nil).to_a.each do |row|
        next unless row.is_a?(Hash) && row['node']
        row.each do |key, value|
          next if key == 'node'
          by_node[row['node']] << { 'key' => key, 'value' => value,
                                    'record' => ".yidam/computed/#{File.basename(file)}" }
        end
      end
    end
    by_node
  end
end

def catalog_entry(path)
  text = File.read(File.join(OPT[:root], path)) rescue (return nil)
  front = text[/\A---\n(.*?)\n---/m, 1]
  meta = (YAML.safe_load(front.to_s, permitted_classes: [Date, Time]) rescue nil) || {}
  locator = meta['location'].to_a.map { |l| l['value'] }.compact.first
  { 'id' => path.sub(%r{\A\.yidam/}, '').sub(/\.md\z/, ''), 'name' => meta['name'].to_s,
    'locator' => locator }
end

def tokens(text)
  (text.to_s.size / 4.0).ceil
end

# ── §1: the evidence object ─────────────────────────────────────────────────────────────

# §1.2, in order: covers, the route, then each node's passage, values, claims and sources,
# filled to the budget. An item that does not fit is counted under `omitted` by its kind.
def evidence(question)
  covers = yidam('covers', question)
  object = {
    'question' => question,
    'corpus' => File.basename(OPT[:root]),
    'commit' => git_head,
    'covers' => covers.slice('covered', 'matched', 'unmatched', 'share'),
    'route' => { 'kind' => 'retrieve', 'k' => OPT[:k] },
    'items' => [],
    'omitted' => Hash.new(0)
  }
  # §1.2 step 1: where the corpus has no word for the question, the object holds no items.
  if covers['matched'].to_i.zero?
    object['omitted'] = {}
    return seal(object)
  end

  found = yidam('retrieve', question, '--k', OPT[:k].to_s, '--text', 'passage')
  object['degraded_reason'] = found['degraded_reason']
  nodes = found['results'].to_a

  candidates = []
  nodes.each do |n|
    candidates << { 'kind' => 'passage', 'node' => n['id'], 'label' => n['label'],
                    'text' => n['text'] }
  end
  nodes.each do |n|
    computed_values[n['id']].each do |v|
      candidates << { 'kind' => 'value', 'node' => n['id'], 'key' => v['key'],
                      'value' => v['value'], 'record' => v['record'],
                      'text' => "#{v['key']} = #{v['value']}" }
    end
  end
  claims_by_node = nodes.reject { |n| n['class'].to_s.empty? || n['path'].to_s.include?('/catalog/') }
                        .map { |n| yidam('claims', '--node', n['id'], '--k', '200')['claims'].to_a }
  # One claim of each node in turn, so the first node cannot spend the whole budget.
  (claims_by_node.map(&:size).max || 0).times do |i|
    claims_by_node.each do |claims|
      c = claims[i] or next
      candidates << { 'kind' => 'claim', 'node' => c['node'], 'standing' => c['standing'],
                      'text' => c['text'], 'cites' => c['sources'].to_a }
    end
  end

  spent = 0
  kept_sources = {}
  candidates.each do |item|
    cost = tokens(item['text'])
    if spent + cost > OPT[:budget]
      object['omitted'][item['kind']] += 1
      next
    end
    spent += cost
    object['items'] << item
    item['cites'].to_a.each { |s| kept_sources[s] = true } if item['kind'] == 'claim'
  end
  # §1.2 step 4: the sources the kept claims cite, after everything else.
  kept_sources.each_key do |path|
    entry = catalog_entry(path) or next
    text = [entry['name'], entry['locator']].compact.join(' — ')
    cost = tokens(text)
    if spent + cost > OPT[:budget]
      object['omitted']['source'] += 1
      next
    end
    spent += cost
    object['items'] << { 'kind' => 'source', 'id' => entry['id'], 'text' => text }
  end
  # A claim names its sources by handle where the source was kept.
  object['items'].each_with_index { |item, i| item['handle'] = "e#{i + 1}" }
  by_id = object['items'].select { |i| i['kind'] == 'source' }.to_h { |i| [i['id'], i['handle']] }
  object['items'].each do |item|
    next unless item['kind'] == 'claim'
    item['cites'] = item['cites'].map { |p| by_id[p.sub(%r{\A\.yidam/}, '').sub(/\.md\z/, '')] }.compact
  end
  object['omitted'] = object['omitted'].to_h
  seal(object)
end

def canonical(value)
  case value
  when Hash then '{' + value.keys.sort.map { |k| "#{k.to_json}:#{canonical(value[k])}" }.join(',') + '}'
  when Array then '[' + value.map { |v| canonical(v) }.join(',') + ']'
  else value.to_json
  end
end

def seal(object)
  object['digest'] = Digest::SHA256.hexdigest(canonical(object.reject { |k, _| k == 'digest' }))
  object
end

# ── the model ───────────────────────────────────────────────────────────────────────────

# Temperature 0 and a fixed seed, for every arm: one run is read, so it has to be the same
# run each time. The shipped path samples at the model's own defaults.
def chat(messages, format = nil)
  uri = URI("#{OPT[:endpoint]}/api/chat")
  body = { model: OPT[:model], stream: false, messages: messages,
           options: { temperature: 0, seed: 0, num_ctx: OPT[:num_ctx],
                      num_predict: OPT[:num_predict] } }
  body[:format] = format if format
  res = Net::HTTP.start(uri.host, uri.port, read_timeout: 600) do |http|
    http.post(uri.path, body.to_json, 'Content-Type' => 'application/json')
  end
  abort "model endpoint said #{res.code}: #{res.body[0, 300]}" unless res.code == '200'
  reply = JSON.parse(res.body)
  { 'text' => reply.dig('message', 'content').to_s, 'prompt_tokens' => reply['prompt_eval_count'],
    'answer_tokens' => reply['eval_count'] }
end

# Arm A's messages: `askQuestion` in assets/web/main.js, character for character.
def arm_a_messages(question, rows)
  context = rows.map { |s| "- #{s['label']}: #{s['text']}" }.join("\n")
  [{ role: 'system', content:
      'You answer questions about a specific knowledge corpus. Ground every answer in the ' \
      'provided corpus nodes; if they do not contain the answer, say so plainly.' \
      "\n\nCorpus nodes:\n#{context.empty? ? '(no vector index available)' : context}" },
   { role: 'user', content: question }]
end

def render_item(item)
  head = case item['kind']
         when 'passage' then "passage, #{item['label']}"
         when 'claim' then "claim, #{item['standing']}"
         when 'value' then "computed value for #{item['node']}"
         when 'source' then 'source'
         end
  "#{item['handle']} (#{head}): #{item['text']}"
end

ARM_B_RULES = <<~TEXT.strip
  Answer the question using only the numbered evidence above.
  - Give one or more short sentences. For each, list the handles (e1, e2, ...) of the evidence it rests on.
  - Use only what the evidence says. Copy numbers exactly as the evidence gives them.
  - If the evidence does not answer the question, give an empty list of sentences.
TEXT

ARM_B_FREE = <<~TEXT.strip
  Answer the question using only the numbered evidence above.
  - Write one sentence per line.
  - End every sentence with the handle of each evidence item it rests on, like [e2] or [e2][e5].
  - Use only what the evidence says. Copy numbers exactly as the evidence gives them.
  - If the evidence does not answer the question, write exactly one line: ABSTAIN
TEXT

def arm_b_messages(object)
  shown = object['items'].empty? ? '(the corpus has no evidence for this question)' :
          object['items'].map { |i| render_item(i) }.join("\n\n")
  rules = OPT[:free_text] ? ARM_B_FREE : ARM_B_RULES
  [{ role: 'system', content: 'You answer one question about a knowledge corpus from numbered evidence.' },
   { role: 'user', content: "Evidence:\n\n#{shown}\n\n#{rules}\n\nQuestion: #{object['question']}" }]
end

# The answer format of §2.1 as a schema. A handle is one of the object's own, so the model
# cannot write one that is not there.
def answer_schema(object)
  handles = object['items'].map { |i| i['handle'] }
  sentence = { type: 'object', required: %w[text handles],
               properties: { text: { type: 'string' },
                             handles: { type: 'array', minItems: 1, maxItems: 4,
                                        items: handles.empty? ? { type: 'string' } : { type: 'string', enum: handles } } } }
  # No `abstain` flag: asked for one first, the model sets it true on every question. An
  # empty list is the abstention.
  { type: 'object', required: %w[sentences],
    properties: { sentences: { type: 'array', maxItems: handles.empty? ? 0 : 6, items: sentence } } }
end

# ── §2: the answer format and the checker ───────────────────────────────────────────────

# §2.1: a list of sentences, each with the handles it rests on, and the object's digest.
def parse_answer(text, digest)
  unless OPT[:free_text]
    doc = (JSON.parse(text) rescue nil)
    # An answer the endpoint cut short is not JSON. It is kept as one uncited sentence, so the
    # checker refuses it and a person still reads what was said.
    return { 'digest' => digest, 'sentences' => [{ 'kind' => 'sentence', 'text' => text.strip, 'handles' => [] }] } unless doc.is_a?(Hash)
    listed = doc['sentences'].to_a.select { |x| x.is_a?(Hash) && !x['text'].to_s.strip.empty? }
    if listed.empty?
      return { 'digest' => digest, 'sentences' => [{ 'kind' => 'abstain', 'text' => 'ABSTAIN', 'handles' => [] }] }
    end
    return { 'digest' => digest, 'sentences' => listed.map { |x|
      { 'kind' => 'sentence', 'text' => x['text'].strip, 'handles' => x['handles'].to_a.map(&:to_s).uniq }
    } }
  end
  sentences = text.lines.map(&:strip).reject(&:empty?).map do |line|
    if line.gsub(/[^A-Za-z]/, '').upcase == 'ABSTAIN'
      { 'kind' => 'abstain', 'text' => line, 'handles' => [] }
    else
      { 'kind' => 'sentence', 'text' => line, 'handles' => line.scan(/\[(e\d+)\]/).flatten.uniq }
    end
  end
  { 'digest' => digest, 'sentences' => sentences }
end

def numbers_in(text)
  text.gsub(/\[e\d+\]/, ' ').scan(/(?<![\w.])\d[\d,]*(?:\.\d+)?/).map { |n| n.delete(',').sub(/\.\z/, '') }
end

def holds_number?(haystack, number)
  haystack.delete(',') =~ /(?<![\d.])#{Regexp.escape(number)}(?!\d|\.\d)/ ? true : false
end

# §2.2. Each failure names its rule and the sentence it is about.
def check(answer, object)
  failures = []
  items = object['items'].to_h { |i| [i['handle'], i] }
  failures << { 'rule' => 'stale-evidence' } unless answer['digest'] == object['digest']
  sentences = answer['sentences']
  failures << { 'rule' => 'uncited', 'sentence' => 0, 'detail' => 'the answer is empty' } if sentences.empty?
  if items.empty? && !(sentences.size == 1 && sentences[0]['kind'] == 'abstain')
    failures << { 'rule' => 'answered-from-nothing' }
  end
  sentences.each_with_index do |s, i|
    next if s['kind'] == 'abstain'
    if s['handles'].empty?
      failures << { 'rule' => 'uncited', 'sentence' => i + 1 }
      next
    end
    unknown = s['handles'].reject { |h| items.key?(h) }
    unless unknown.empty?
      failures << { 'rule' => 'unknown-handle', 'sentence' => i + 1, 'detail' => unknown.join(' ') }
    end
    cited = s['handles'].map { |h| items[h] }.compact
    cited_text = cited.map { |c| [c['text'], c['label'], c['value']].compact.join(' ') }.join("\n")
    numbers_in(s['text']).each do |n|
      next if holds_number?(cited_text, n)
      failures << { 'rule' => 'unsourced-number', 'sentence' => i + 1, 'detail' => n }
    end
    s['text'].scan(/"([^"]{8,})"/).flatten.each do |quote|
      next if cited_text.include?(quote)
      failures << { 'rule' => 'misquoted', 'sentence' => i + 1, 'detail' => quote[0, 60] }
    end
  end
  failures
end

RANK = { 'verified' => 0, 'inference' => 1, 'open' => 2 }.freeze

# §2.3: the weakest standing among a sentence's cited claims is printed beside it.
def render_checked(answer, object)
  items = object['items'].to_h { |i| [i['handle'], i] }
  answer['sentences'].map do |s|
    next 'The corpus does not answer this.' if s['kind'] == 'abstain'
    standings = s['handles'].map { |h| items[h] && items[h]['standing'] }.compact
    weakest = standings.max_by { |x| RANK[x] || 0 }
    tag = %w[inference open].include?(weakest) ? " [#{weakest}]" : ''
    "#{s['text']}#{tag}"
  end.join("\n")
end

# ── the run ─────────────────────────────────────────────────────────────────────────────

set = YAML.safe_load(File.read(File.join(OPT[:root], '.yidam/bench/questions.yml')))
questions = set['questions']
questions = questions.select { |q| OPT[:only].include?(q['id']) } if OPT[:only]
questions = questions.first(OPT[:limit]) if OPT[:limit]
abort 'no questions selected' if questions.empty?
FileUtils.mkdir_p(File.join(OPT[:out], 'evidence'))

rows_out, rows_err, rows_status = Open3.capture3(OPT[:rows], OPT[:root], '5',
                                                 stdin_data: questions.map { |q| q['question'] }.join("\n"))
abort "phase0_rows failed: #{rows_err[-400..]}" unless rows_status.success?
arm_a_rows = JSON.parse(rows_out)['asked'].map { |a| a['rows'] }

File.write(File.join(OPT[:out], 'run.json'), JSON.pretty_generate(
  'corpus' => File.basename(OPT[:root]), 'commit' => git_head, 'model' => OPT[:model],
  'endpoint' => OPT[:endpoint], 'temperature' => 0, 'seed' => 0, 'num_ctx' => OPT[:num_ctx],
  'budget' => OPT[:budget], 'k' => OPT[:k], 'num_predict' => OPT[:num_predict],
  'arm_b_format' => OPT[:free_text] ? 'free text' : 'constrained to the answer schema', 'questions' => questions.size,
  'yidam' => `#{OPT[:yidam]} --version`.strip
))

results = File.open(File.join(OPT[:out], 'results.jsonl'), 'w')
questions.each_with_index do |q, i|
  warn "#{i + 1}/#{questions.size} #{q['id']}"
  base = q.slice('id', 'kind', 'question')

  a = chat(arm_a_messages(q['question'], arm_a_rows[i]))
  results.puts(base.merge('arm' => 'A', 'answer' => a['text'], 'prompt_tokens' => a['prompt_tokens'],
                          'rows' => arm_a_rows[i].map { |r| r.slice('path', 'passage', 'score') }).to_json)

  object = evidence(q['question'])
  File.write(File.join(OPT[:out], 'evidence', "#{q['id']}.json"), JSON.pretty_generate(object))
  b = chat(arm_b_messages(object), OPT[:free_text] ? nil : answer_schema(object))
  answer = parse_answer(b['text'], object['digest'])
  said = answer['sentences'].map { |x| x['kind'] == 'abstain' ? 'ABSTAIN' : "#{x['text']} #{x['handles'].map { |h| "[#{h}]" }.join}" }.join("\n")
  results.puts(base.merge('arm' => 'B', 'answer' => said, 'raw' => b['text'], 'prompt_tokens' => b['prompt_tokens'],
                          'sentences' => answer['sentences'], 'digest' => object['digest'],
                          'items' => object['items'].size, 'omitted' => object['omitted']).to_json)

  failures = check(answer, object)
  shown = failures.empty? ? render_checked(answer, object) : nil
  results.puts(base.merge('arm' => 'C', 'refused' => !failures.empty?, 'failures' => failures,
                          'answer' => shown, 'sentences' => failures.empty? ? answer['sentences'] : [],
                          'digest' => object['digest']).to_json)
  results.flush
end
results.close
warn "wrote #{File.join(OPT[:out], 'results.jsonl')}"
