//! What the tools say of a design, and the changes that `change_design` takes.

use super::edits::one;
use crate::guide::guide;
use crate::project::{DesignView, Res, State, Test};
use serde_json::{Value, json};

/// As a JSON schema: those of `DesignEdit`.
pub fn changes() -> Value {
    let text = |about: &str| json!({ "type": "string", "description": about });
    let source = text(
        "Where it comes from: the user, a drawing, a datasheet or a measurement, with its link or file. Leave it out if there is none, and it is listed as an assumption. Never make one up",
    );
    let options = json!({ "type": "array", "description": "All of them", "items": {
        "type": "object", "additionalProperties": false, "required": ["name"],
        "properties": { "name": text("Short, such as One gap"), "about": text("What speaks for and against it") },
    } });
    let answer = text("What was learned. It needs a source");
    let answer_source = text("Where the answer is from, with its link or file");
    let not_known = json!({ "type": "boolean", "description": "true: it was looked for and can't be found. Not for what nobody has looked for yet" });
    let decision = text("Its key, such as D1");
    json!([
        one("add_requirement", "What the part has to do, one thing at a time.", &["text"], json!({ "text": text("Such as: The cap is 15.2 mm wide"), "source": source })),
        one(
            "change_requirement",
            "Only what is given changes. A source settles an assumption.",
            &["requirement"],
            json!({ "requirement": text("Its key, such as R1"), "text": text("What the part has to do"), "source": source })
        ),
        one(
            "add_finding",
            "Something that the design depends on. Without an answer it is still to be found out.",
            &["question"],
            json!({ "question": text("Such as: What hole does the switch need?"), "answer": answer, "source": answer_source, "not_known": not_known })
        ),
        one(
            "change_finding",
            "Only what is given changes.",
            &["finding"],
            json!({ "finding": text("Its key, such as F1"), "question": text("What is to be found out"), "answer": answer, "source": answer_source, "not_known": not_known })
        ),
        one(
            "add_decision",
            "A question that can be answered in several ways, and the options.",
            &["question"],
            json!({ "question": text("Such as: One gap or three?"), "options": options })
        ),
        one(
            "change_decision",
            "Only what is given changes, and only while the question is open.",
            &["decision"],
            json!({ "decision": decision, "question": text("The question"), "options": options })
        ),
        one(
            "decide",
            "Records which option was chosen. Ask the user first, unless they left it to you: then say so in `why`.",
            &["decision", "chosen", "why"],
            json!({ "decision": decision, "chosen": text("The name of the option"), "why": text("The reason, and who chose") })
        ),
        one("reopen", "Takes a decision back, so that the question is open again.", &["decision"], json!({ "decision": decision })),
        one(
            "add_revision",
            "The design files as they are now, for the user to look at and approve or send back. Only once no question is open. It is refused if a file is missing that the way the part is made needs. Any later change to one of the files takes a new revision. JobView tests the files itself where it can, and says what is left: see run_checks and report_check.",
            &["what", "files"],
            json!({
                "what": text("What changed since the one before, and why"),
                "files": { "type": "array", "minItems": 1, "items": { "type": "string" }, "description": "All of its files, by their paths from the design's folder: what it is drawn from and what comes out of that, such as lid.py, lid.step and lid.3mf" },
            })
        ),
        one(
            "run_checks",
            "JobView tests the newest revision again, such as once the printer is known or KiCad is installed. For other files, add a revision instead.",
            &[],
            json!({})
        ),
        one(
            "report_check",
            "How a test of the newest revision went that JobView can't run itself. It is shown as what you say, not as tested by JobView. If the user has approved the revision already, they have to look at it again.",
            &["test", "outcome", "says"],
            json!({
                "test": { "enum": Test::ALL, "description": Test::ALL.map(|t| format!("{}: {t}", json!(t).as_str().unwrap_or_default())).join(". ") },
                "outcome": { "enum": ["passed", "failed", "assumed"], "description": "passed or failed only if you really tested it. assumed: it can't be tested, or it failed and there is a good reason to go on all the same" },
                "says": text("How it was tested and what came of it, or why it is assumed"),
            })
        ),
        one(
            "record_trial",
            "How the trial piece of the approved revision turned out: the first one that was made. Only what the user says: they measure it. If it passed or none is needed, the design is released: its files become the part's design files. If it failed, the works order that made it is back to not started, and the design needs a new revision.",
            &["outcome", "says"],
            json!({
                "outcome": { "enum": ["passed", "failed", "skipped"], "description": "skipped only if the user says that they want no trial piece" },
                "says": text("What was measured and seen, and what is wrong with it if it failed. Or why the user wants none"),
                "measured": { "type": "array", "description": "What it settles. It can only pass if each assumption is here, or was accepted by the user", "items": {
                    "type": "object", "additionalProperties": false, "required": ["key", "found"],
                    "properties": { "key": text("Of a requirement without a source or a finding that isn't known, such as R2"), "found": text("What was measured, such as 15.1 mm") },
                } },
            })
        ),
        one("remove", "Takes out what was entered by mistake.", &["key"], json!({ "key": text("Of a requirement, a finding or a decision, such as R1") })),
    ])
}

/// The design of a part, by the key of the part.
pub fn of<'a>(s: &'a State, part: &str) -> Option<&'a DesignView> {
    s.designs.iter().find(|d| d.design.part == part)
}

pub fn brief(s: &State, d: &DesignView) -> Value {
    json!({ "part": super::name(s, &d.design.part), "key": d.design.part, "phase": d.phase, "missing": d.missing, "assumptions": d.assumptions.len(), "to_settle": d.to_settle.len(), "to_review": d.to_review, "to_try": d.to_try })
}

/// `rules`: the project's own for its designs.
pub fn whole(s: &State, part: &str, rules: Res<Option<String>>) -> Res<Value> {
    let d = of(s, part).ok_or_else(|| format!("{} has no design yet. start_design begins one, for a part that is made.", super::name(s, part)))?;
    let mut v = brief(s, d);
    v["assumptions"] = json!(d.assumptions);
    v["to_settle"] = json!(d.to_settle);
    v["not_known"] = json!(d.not_known);
    v["requirements"] = json!(d.design.requirements);
    v["findings"] = json!(d.design.findings);
    v["decisions"] = json!(d.design.decisions);
    v["revisions"] = json!(
        d.design
            .revisions
            .iter()
            .map(|r| json!({
                "number": r.number, "made_on": r.made_on, "what": r.what, "files": r.files.iter().map(|f| &f.file).collect::<Vec<_>>(),
                "verdict": r.verdict, "reviewed_on": r.reviewed_on, "comment": r.comment, "trial": r.trial,
            }))
            .collect::<Vec<_>>()
    );
    v["changed_since"] = json!(d.changed);
    v["checks"] = json!(d.checks);
    v["design_folder"] = json!(s.design);
    v["guide"] = json!(guide(d, rules));
    Ok(v)
}
