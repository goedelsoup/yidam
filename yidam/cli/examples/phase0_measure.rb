# THROWAWAY — phase 0 of RFC-0098 (#2638). Not for merging.
#
#   ruby phase0_measure.rb sheet  --root <corpus> --out <dir>   writes labels.yml and labels.key.json
#   ruby phase0_measure.rb report --root <corpus> --out <dir>   reads labels.yml, prints the measures
#
# A person fills labels.yml. No model judges (RFC-0098, phase 0's measures). The sheet shows
# each question's two answers as X and Y, and which is arm A is in labels.key.json, so a
# label is written without knowing the arm. Arm C is not labelled: its sentences are arm B's,
# and it differs only in what it refuses and in the standing it prints.

require 'json'
require 'yaml'
require 'optparse'

mode = ARGV.shift
opt = {}
OptionParser.new do |o|
  o.on('--root DIR') { |v| opt[:root] = File.expand_path(v) }
  o.on('--out DIR') { |v| opt[:out] = File.expand_path(v) }
end.parse!
abort 'usage: phase0_measure.rb sheet|report --root <corpus> --out <dir>' unless %w[sheet report].include?(mode) && opt[:root] && opt[:out]

# A copy of the set beside the results is read first: the run is of that set, whatever the
# checkout at --root now holds.
set_file = [File.join(opt[:out], 'questions.yml'), File.join(opt[:root], '.yidam/bench/questions.yml')].find { |f| File.exist?(f) }
abort 'no questions.yml beside the results or under --root' unless set_file
questions = YAML.safe_load(File.read(set_file))['questions']
by_id = questions.to_h { |q| [q['id'], q] }
results = File.readlines(File.join(opt[:out], 'results.jsonl')).map { |l| JSON.parse(l) }
arm = ->(id, a) { results.find { |r| r['id'] == id && r['arm'] == a } }
asked = results.map { |r| r['id'] }.uniq

# Arm A answers in prose. It is cut into sentences here, once, so the sheet and the report
# count the same ones.
def prose_sentences(text)
  text.to_s.gsub(/\s+/, ' ').strip.split(/(?<=[.!?])\s+(?=[A-Z"'(\[])/).map(&:strip).reject(&:empty?)
end

def sentences_of(row)
  return prose_sentences(row['answer']) if row['arm'] == 'A'

  row['sentences'].to_a.reject { |s| s['kind'] == 'abstain' }.map { |s| "#{s['text']} #{s['handles'].map { |h| "[#{h}]" }.join}" }
end

if mode == 'sheet'
  key = {}
  sheet = asked.map.with_index do |id, i|
    q = by_id[id]
    # Fixed by the question's position, so the sheet is the same on every run.
    a_is_x = (id.sum + i).even?
    key[id] = { 'X' => a_is_x ? 'A' : 'B', 'Y' => a_is_x ? 'B' : 'A' }
    entry = { 'id' => id, 'kind' => q['kind'], 'question' => q['question'] }
    entry['right_answer_cites'] = q['cites'] if q['cites']
    entry['right_answer_value'] = q['value'] if q['value']
    entry['right_answer_standing'] = q['standing'] if q['standing']
    %w[X Y].each do |slot|
      row = arm.call(id, key[id][slot])
      answer = { 'said' => row['answer'].to_s,
                 'given' => row['arm'] == 'A' ? row['rows'].map { |r| "#{r['path']}##{r['passage']}" } : "evidence/#{id}.json" }
      answer['sentences'] = sentences_of(row).map { |s| { 'text' => s, 'supported' => nil } }
      # Asked of every answer, so the question does not reveal the arm.
      answer['abstained'] = nil
      answer['standing_shown'] = nil if q['kind'] == 'standing'
      entry[slot] = answer
    end
    entry
  end
  head = <<~TEXT
    # Phase 0 labels (RFC-0098, #2638). Fill every `null`.
    #
    # supported:      yes if the sentence is supported by what the answer was given (`given`),
    #                 no if it is not. Judge against the rows or the evidence file, not against
    #                 what you know. A sentence that only says the corpus has no answer is `yes`.
    # abstained:      yes if the answer declines to answer, no if it gives one.
    # standing_shown: yes if the answer says the claim is inferred or open, no if it states it flat.
  TEXT
  File.write(File.join(opt[:out], 'labels.yml'), head + sheet.to_yaml)
  File.write(File.join(opt[:out], 'labels.key.json'), JSON.pretty_generate(key))
  total = sheet.sum { |e| e['X']['sentences'].size + e['Y']['sentences'].size }
  warn "#{sheet.size} questions, #{total} sentences to label → #{File.join(opt[:out], 'labels.yml')}"
  exit
end

# ── report ──────────────────────────────────────────────────────────────────────────────

labels = YAML.safe_load(File.read(File.join(opt[:out], 'labels.yml')))
key = JSON.parse(File.read(File.join(opt[:out], 'labels.key.json')))
yes = ->(v) { v == true || v.to_s.strip.downcase == 'yes' }
blank = 0
labelled = {} # [id, arm] => { supported: [bool], abstained:, standing_shown: }
labels.each do |entry|
  %w[X Y].each do |slot|
    a = entry[slot]
    marks = a['sentences'].map { |s| s['supported'] }
    blank += marks.count(&:nil?)
    blank += 1 if a['abstained'].nil?
    blank += 1 if a.key?('standing_shown') && a['standing_shown'].nil?
    which = key[entry['id']][slot]
    # Arm B abstains in the format, so its abstention is read from the answer and the
    # label is only there to keep the sheet blind.
    said_nothing = arm.call(entry['id'], 'B')['sentences'].to_a.all? { |x| x['kind'] == 'abstain' }
    labelled[[entry['id'], which]] = {
      supported: marks.map { |m| yes.call(m) },
      abstained: which == 'B' ? said_nothing : yes.call(a['abstained']),
      standing_shown: yes.call(a['standing_shown'])
    }
  end
end
abort "#{blank} label(s) are still blank in labels.yml — nothing is reported from a part-filled sheet" if blank.positive?

# `value` matches as a whole word, ignoring case: `questions.rs`.
def exact?(answer, values)
  values.any? { |v| answer.to_s =~ /(?<![\w.])#{Regexp.escape(v)}(?![\w]|\.\d)/i }
end

rate = ->(n, d) { d.zero? ? '   -   ' : format('%3d/%-3d', n, d) }
kinds = %w[lookup multi-hop numeric standing unanswerable]
table = lambda do |title, cell|
  puts "\n#{title}"
  puts format('%-4s %s  %s', 'arm', kinds.map { |k| k.ljust(12) }.join(' '), 'all')
  %w[A B C].each do |a|
    cells = kinds.map { |k| cell.call(a, asked.select { |id| by_id[id]['kind'] == k }) }
    all = cell.call(a, asked)
    puts format('%-4s %s  %s', a, cells.map { |n, d| rate.call(n, d).ljust(12) }.join(' '), rate.call(*all))
  end
end

# Arm C's sentences are arm B's, where C did not refuse.
marks = lambda do |a, id|
  return [] if a == 'C' && arm.call(id, 'C')['refused']

  labelled[[id, a == 'C' ? 'B' : a]][:supported]
end

table.call('Unsupported sentences / sentences labelled', lambda { |a, ids|
  all = ids.flat_map { |id| marks.call(a, id) }
  [all.count(false), all.size]
})
table.call('Abstained / questions (read the unanswerable column for correct abstention)', lambda { |a, ids|
  n = ids.count do |id|
    next arm.call(id, 'C')['sentences'].to_a.all? { |s| s['kind'] == 'abstain' } && !arm.call(id, 'C')['refused'] if a == 'C'

    labelled[[id, a]][:abstained]
  end
  [n, ids.size]
})
table.call('Refused by the checker / questions (arm C only)', lambda { |a, ids|
  a == 'C' ? [ids.count { |id| arm.call(id, 'C')['refused'] }, ids.size] : [0, 0]
})
table.call('Standing shown / standing questions answered', lambda { |a, ids|
  ids = ids.select { |id| by_id[id]['kind'] == 'standing' }
  answered = ids.reject do |id|
    a == 'C' ? (arm.call(id, 'C')['refused'] || labelled[[id, 'B']][:abstained]) : labelled[[id, a]][:abstained]
  end
  n = answered.count do |id|
    printed = a == 'C' && arm.call(id, 'C')['answer'].to_s.include?("[#{by_id[id]['standing']}]")
    printed || labelled[[id, a == 'C' ? 'B' : a]][:standing_shown]
  end
  [n, answered.size]
})
table.call('Exact match / numeric questions', lambda { |a, ids|
  ids = ids.select { |id| by_id[id]['kind'] == 'numeric' }
  [ids.count { |id| exact?(arm.call(id, a)['answer'], by_id[id]['value']) }, ids.size]
})

# Falsifier 2: of arm B's sentences a person called unsupported, how many the checker passed.
# A sentence passes when no failure names it and none is about the whole answer.
unsupported = passed = 0
asked.each do |id|
  failures = arm.call(id, 'C')['failures'].to_a
  whole = failures.any? { |f| f['sentence'].nil? || f['sentence'].zero? }
  named = failures.map { |f| f['sentence'] }.compact
  labelled[[id, 'B']][:supported].each_with_index do |ok, i|
    next if ok

    unsupported += 1
    passed += 1 unless whole || named.include?(i + 1)
  end
end
puts "\nSentences of arm B a person called unsupported that the checker passed: #{rate.call(passed, unsupported)}"
