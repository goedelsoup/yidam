//! MCP prompts — the corpus's skills, offered for a user to invoke (#1677).
//!
//! # A prompt is a skill resource, invoked
//!
//! `prompts/list` answered `[]` while `resources/list` offered every skill in `.yidam/skills/`
//! as `yidam://skills/<name>`. A client with no plugin got the tools and could browse the
//! guidance, but had nothing to put in front of a user as a command. Each prompt here is one
//! of those skills: its name is the skill's `{name}`, and [`get`] answers with what
//! `resources/read` answers for that URI, read through the same reader. So no prompt says
//! something its resource does not, and there is no second list of which skills exist.
//!
//! # The plugin's skills are served too (#2229)
//!
//! Only Claude Code read `yidam/plugin/skills/`. They are now compiled into the binary from
//! those same files and offered beside the corpus's own (see `plugin_skills`). This header
//! used to leave them out, on the ground that compiling them in would be "a second copy of the
//! plugin": that holds for a copy someone maintains, and these are `include_str!` of the
//! plugin's files, so the plugin's `SKILL.md` stays the single source. A corpus's own skill of
//! the same name shadows the plugin's. The prelude's skills, vendored to `.yidam/.vendor/`,
//! remain unserved.

use serde_json::{json, Value};

use super::{resources, RpcError, ServerState};

/// One prompt: a skill, by the name its resource URI takes.
struct Prompt<'a> {
    name: &'a str,
    /// The skill's own `description:`, when its header states one.
    description: Option<String>,
}

/// Every prompt there is, in the order `resources/list` names the skills.
///
/// [`list`] renders this and [`get`] searches it, so a prompt is fetched exactly when it is
/// listed.
fn prompts(state: &ServerState) -> impl Iterator<Item = Prompt<'_>> {
    state
        .served_skills()
        .into_iter()
        .map(|(name, text)| Prompt {
            name,
            description: crate::parse::parse_frontmatter(text).description,
        })
}

/// `prompts/list`: every skill the corpus holds, with no arguments, since a skill takes none.
///
/// No `nextCursor`. The listing is one page, as `resources/list` is.
pub(crate) fn list(state: &ServerState) -> Value {
    let prompts: Vec<Value> = prompts(state)
        .map(|p| {
            let mut entry = json!({"name": p.name});
            if let Some(description) = p.description {
                entry["description"] = json!(description);
            }
            entry
        })
        .collect();
    json!({"prompts": prompts})
}

/// `prompts/get`: one user message holding the text of the skill's file.
///
/// The text is the `resources/read` answer for `yidam://skills/<name>`, header included, so a
/// client reading the prompt and one reading the resource see the same bytes.
///
/// **A skill takes no arguments, and one given is refused.** The specification asks a server
/// to validate what it is given, and a value the prompt would silently drop reads to its
/// sender as one it used.
pub(crate) fn get(state: &ServerState, params: &Value) -> Result<Value, RpcError> {
    let name = params["name"]
        .as_str()
        .ok_or_else(|| RpcError::invalid_params("missing prompt name"))?;
    let prompt = prompts(state)
        .find(|p| p.name == name)
        .ok_or_else(|| RpcError::invalid_params(format!("unknown prompt: {name}")))?;
    match &params["arguments"] {
        Value::Null => {}
        Value::Object(given) if given.is_empty() => {}
        other => {
            return Err(RpcError::invalid_params(format!(
                "prompt {name} takes no arguments, and was given {other}"
            )))
        }
    }
    let read = resources::read(state, &resources::skill_uri(name))?;
    let text = read["contents"][0]["text"].clone();
    let mut result = json!({
        "messages": [{"role": "user", "content": {"type": "text", "text": text}}]
    });
    if let Some(description) = prompt.description {
        result["description"] = json!(description);
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::super::tests::test_state;
    use super::*;

    /// What `method` answers over the dispatch both transports reach, not the function behind it.
    fn served(state: &mut ServerState, method: &str, params: Value) -> Result<Value, RpcError> {
        super::super::handle(state, method, &params)
    }

    fn with_skills(skills: &[(&str, &str)]) -> ServerState {
        let mut state = test_state();
        state.skills = skills
            .iter()
            .map(|(n, t)| (n.to_string(), t.to_string()))
            .collect();
        state
    }

    fn names(listing: &Value) -> Vec<String> {
        listing["prompts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["name"].as_str().unwrap().to_string())
            .collect()
    }

    /// The one property this surface has: what is listed is what is fetched, and what is
    /// fetched is the skill resource's text.
    #[test]
    fn every_listed_prompt_is_fetched_as_the_text_of_its_skill_resource() {
        let mut state = with_skills(&[
            (
                "triage",
                "---\nname: triage\ndescription: Sort the inbox.\nstatus: built\n---\n\nStep one.\n",
            ),
            ("bare", "No header at all.\n"),
        ]);
        let listed = served(&mut state, "prompts/list", json!({})).unwrap();
        assert_eq!(names(&listed)[..2], ["triage", "bare"]);
        assert_eq!(listed["prompts"][0]["description"], "Sort the inbox.");
        assert!(
            listed["prompts"][1].get("description").is_none(),
            "a skill that states no description is listed with none, not an empty one"
        );

        for prompt in listed["prompts"].as_array().unwrap() {
            let name = prompt["name"].as_str().unwrap();
            let got = served(&mut state, "prompts/get", json!({"name": name}))
                .unwrap_or_else(|e| panic!("{name} is listed and not fetched: {}", e.message));
            let read = served(
                &mut state,
                "resources/read",
                json!({"uri": format!("yidam://skills/{name}")}),
            )
            .unwrap();
            let messages = got["messages"].as_array().unwrap();
            assert_eq!(messages.len(), 1, "{name}: {got}");
            assert_eq!(messages[0]["role"], "user");
            assert_eq!(messages[0]["content"]["type"], "text");
            assert_eq!(
                messages[0]["content"]["text"], read["contents"][0]["text"],
                "{name} says something its resource does not"
            );
            assert_eq!(got.get("description"), prompt.get("description"));
        }
    }

    /// A prompt has the shape the contract declares (#2604): each field it lists and no other,
    /// the required ones always, no arguments, and one message of the declared role and type.
    /// No name is compared, because no name is in the contract.
    #[test]
    fn a_prompt_has_the_shape_the_contract_declares() {
        use std::collections::BTreeSet;
        let shape = &super::super::tools::contract()["resources"]["prompt"];
        let fields = |required_only: bool| -> BTreeSet<String> {
            let fields = shape["fields"].as_array().unwrap().iter();
            fields
                .filter(|f| !required_only || f["required"] == true)
                .map(|f| f["name"].as_str().unwrap().to_string())
                .collect()
        };
        let mut state = with_skills(&[
            (
                "triage",
                "---\ndescription: Sort the inbox.\n---\n\nStep one.\n",
            ),
            ("bare", "No header at all.\n"),
        ]);
        let listed = served(&mut state, "prompts/list", json!({})).unwrap();
        let (mut ever, mut always) = (BTreeSet::new(), fields(false));
        for prompt in listed["prompts"].as_array().unwrap() {
            let keys: BTreeSet<String> = prompt.as_object().unwrap().keys().cloned().collect();
            always.retain(|k| keys.contains(k));
            ever.extend(keys);

            let got = served(&mut state, "prompts/get", json!({"name": prompt["name"]})).unwrap();
            let [message] = got["messages"].as_array().unwrap().as_slice() else {
                panic!("more or fewer than one message: {got}");
            };
            assert_eq!(message["role"], shape["message"]["role"]);
            assert_eq!(message["content"]["type"], shape["message"]["type"]);
        }
        assert_eq!(ever, fields(false));
        assert_eq!(always, fields(true));

        // What is declared is that there are none, and a caller that sends one is refused.
        assert_eq!(shape["arguments"]["properties"], json!({}));
        assert_eq!(shape["arguments"]["additionalProperties"], false);
        let given = json!({"name": "bare", "arguments": {"x": "1"}});
        assert_eq!(
            served(&mut state, "prompts/get", given).unwrap_err().code,
            -32602
        );
    }

    /// The other direction: every skill `resources/list` offers is a prompt, so the two
    /// listings cannot name different sets.
    #[test]
    fn every_skill_resource_is_a_prompt() {
        let mut state = test_state();
        let resources = served(&mut state, "resources/list", json!({})).unwrap();
        let skills: Vec<String> = resources["resources"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|r| r["uri"].as_str()?.strip_prefix("yidam://skills/"))
            .map(str::to_string)
            .collect();
        assert!(!skills.is_empty(), "the fixture holds no skill to compare");
        let prompts = served(&mut state, "prompts/list", json!({})).unwrap();
        assert_eq!(names(&prompts), skills);
    }

    /// A corpus with no skills of its own is still offered the plugin's (#2229), and exactly
    /// the ones `plugin_skills` serves.
    #[test]
    fn a_corpus_with_no_skills_lists_the_plugins() {
        let mut state = with_skills(&[]);
        let listed = served(&mut state, "prompts/list", json!({})).unwrap();
        let mut want: Vec<&str> = super::super::plugin_skills::SKILLS
            .iter()
            .map(|(n, _)| *n)
            .collect();
        let mut got = names(&listed);
        got.sort();
        want.sort();
        assert_eq!(got, want);
        assert!(!got.contains(&"starting-a-corpus".to_string()));
    }

    /// A plugin prompt answers with the plugin's file, byte for byte, and its resource reads
    /// the same; a corpus skill of the same name shadows it in both.
    #[test]
    fn a_plugin_prompt_is_the_plugins_file_and_the_corpus_shadows_it() {
        let file = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../plugin/skills/tagging-a-claim/SKILL.md"),
        )
        .expect("the plugin's file is readable");
        let mut state = with_skills(&[]);
        let got = served(
            &mut state,
            "prompts/get",
            json!({"name": "tagging-a-claim"}),
        )
        .unwrap();
        assert_eq!(got["messages"][0]["content"]["text"], file.as_str());
        let read = served(
            &mut state,
            "resources/read",
            json!({"uri": "yidam://skills/tagging-a-claim"}),
        )
        .unwrap();
        assert_eq!(read["contents"][0]["text"], file.as_str());

        let mut state = with_skills(&[("tagging-a-claim", "Mine.\n")]);
        let listed = served(&mut state, "prompts/list", json!({})).unwrap();
        assert_eq!(
            names(&listed)
                .iter()
                .filter(|n| *n == "tagging-a-claim")
                .count(),
            1
        );
        let got = served(
            &mut state,
            "prompts/get",
            json!({"name": "tagging-a-claim"}),
        )
        .unwrap();
        assert_eq!(got["messages"][0]["content"]["text"], "Mine.\n");
    }

    /// The specification's code for an invalid name or argument is -32602, and each refusal
    /// says which it was.
    #[test]
    fn an_unknown_name_a_missing_name_and_an_argument_are_each_refused() {
        let mut state = test_state();
        for (params, says) in [
            (json!({"name": "nope"}), "unknown prompt: nope"),
            (json!({}), "missing prompt name"),
            (
                json!({"name": "my-skill", "arguments": {"x": "1"}}),
                "takes no arguments",
            ),
        ] {
            let err = served(&mut state, "prompts/get", params.clone()).unwrap_err();
            assert_eq!(err.code, -32602, "{params}");
            assert!(err.message.contains(says), "{params}: {}", err.message);
        }
        // An empty arguments object is what a client sends for a prompt with none, and it is
        // not an argument.
        assert!(served(
            &mut state,
            "prompts/get",
            json!({"name": "my-skill", "arguments": {}})
        )
        .is_ok());
    }

    /// A server that answers `prompts/*` must declare the capability (2025-06-18, Prompts).
    #[test]
    fn initialize_declares_the_prompts_capability() {
        let mut state = test_state();
        let init = served(&mut state, "initialize", json!({})).unwrap();
        assert!(
            init["capabilities"]["prompts"].is_object(),
            "{}",
            init["capabilities"]
        );
    }
}
