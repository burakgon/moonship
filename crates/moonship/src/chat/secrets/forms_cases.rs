//! Which pasted lines are keys and which are not, case by case.
//!
//! T3 Code's cases (`packages/client-runtime/src/secretRequest.test.ts`),
//! under the MIT License (see LICENSE-T3CODE), and some more. No key here is
//! one: each is made of a row of letters that goes round.

use super::*;

fn hex(n: usize) -> String {
    "0123456789abcdef".repeat(8)[..n].to_owned()
}

fn base62(n: usize) -> String {
    "aB3dEF5gH7jK9mN1pQ2rS4tU6vW8xY0zA".repeat(8)[..n].to_owned()
}

fn aiza() -> String {
    format!("AIza{}", base62(35))
}

fn name(line: &str) -> Option<String> {
    key(line).map(|key| key.name)
}

fn found(name: &str, value: &str, line: &str) -> Found {
    Found { name: name.into(), value: value.into(), line: line.into() }
}

#[test]
fn names_a_known_key_shape() {
    let of = format!("sk-or-v1-{}", hex(64));
    assert_eq!(key(&format!("{of}\n")), Some(found("OPENROUTER_API_KEY", &of, &format!("{of}\n"))));
    for (line, is) in [
        (format!("ghp_{}", base62(36)), "GITHUB_TOKEN"),
        (format!("sk-ant-api03-{}AA", base62(93)), "ANTHROPIC_API_KEY"),
        (format!("sk-proj-{}T3BlbkFJ{}", base62(74), base62(74)), "OPENAI_API_KEY"),
        (format!("hf_{}", &"aBCdefGH".repeat(5)[..34]), "HF_TOKEN"),
        (aiza(), "GOOGLE_API_KEY"),
    ] {
        assert_eq!(name(&line).as_deref(), Some(is), "{is}");
    }
}

/// Every form of the table, and none of a letter more or fewer.
#[test]
fn each_form_is_known_by_its_whole_length() {
    let openai = |a: usize, b: usize| format!("{}T3BlbkFJ{}", base62(a), base62(b));
    for (begins, rest, is) in [
        ("sk-or-v1-", hex(64), "OPENROUTER_API_KEY"),
        ("sk-ant-api03-", format!("{}AA", base62(93)), "ANTHROPIC_API_KEY"),
        ("sk-ant-admin01-", format!("{}AA", base62(93)), "ANTHROPIC_API_KEY"),
        ("sk-proj-", openai(74, 74), "OPENAI_API_KEY"),
        ("sk-svcacct-", openai(74, 58), "OPENAI_API_KEY"),
        ("sk-admin-", openai(58, 74), "OPENAI_API_KEY"),
        ("sk-proj-", openai(58, 58), "OPENAI_API_KEY"),
        ("sk-", openai(20, 20), "OPENAI_API_KEY"),
        ("ghp_", base62(36), "GITHUB_TOKEN"),
        ("gho_", base62(36), "GITHUB_TOKEN"),
        ("ghu_", base62(36), "GITHUB_TOKEN"),
        ("ghs_", base62(36), "GITHUB_TOKEN"),
        ("ghr_", base62(36), "GITHUB_TOKEN"),
        ("github_pat_", format!("{}_{}", base62(22), base62(59)), "GITHUB_TOKEN"),
        ("AIza", base62(35), "GOOGLE_API_KEY"),
        ("gsk_", base62(52), "GROQ_API_KEY"),
        ("xai-", base62(80), "XAI_API_KEY"),
        ("hf_", "aBCdefGH".repeat(5)[..34].to_owned(), "HF_TOKEN"),
        ("pplx-", base62(48), "PERPLEXITY_API_KEY"),
        ("r8_", base62(37), "REPLICATE_API_TOKEN"),
        ("npm_", base62(36), "NPM_TOKEN"),
        ("lin_api_", base62(40), "LINEAR_API_KEY"),
        ("SG.", format!("{}.{}", base62(22), base62(43)), "SENDGRID_API_KEY"),
    ] {
        let whole = format!("{begins}{rest}");
        assert_eq!(name(&whole).as_deref(), Some(is), "{begins}");
        assert_eq!(name(&whole[..whole.len() - 1]), None, "{begins} without its last");
        assert_eq!(name(&format!("{whole}b")), None, "{begins} and one more");
    }
    // Those whose length is between two.
    for (begins, least, most, is) in [("sk-ant-oat01-", 80, 120, "CLAUDE_CODE_OAUTH_TOKEN"), ("sk_live_", 24, 247, "STRIPE_SECRET_KEY"), ("rk_test_", 24, 247, "STRIPE_SECRET_KEY"), ("xoxb-123456-1234567-", 24, 64, "SLACK_TOKEN"), ("xoxp-123456-123456-9876543210-", 24, 64, "SLACK_TOKEN")] {
        for (n, is) in [(least - 1, None), (least, Some(is)), (most, Some(is)), (most + 1, None)] {
            assert_eq!(name(&format!("{begins}{}", base62(n))).as_deref(), is, "{begins} {n}");
        }
    }
}

#[test]
fn keeps_the_name_of_a_single_name_value_line() {
    let of = format!("gsk_{}", base62(52));
    let line = format!("MY_GROQ=\"{of}\"");
    assert_eq!(key(&line), Some(found("MY_GROQ", &of, &line)));
    assert_eq!(name(&format!("GOOGLE_API_KEY={}", aiza())).as_deref(), Some("GOOGLE_API_KEY"));
}

/// What a shell reads as the same, and what it does not.
#[test]
fn a_line_that_gives_a_name_is_read_as_a_shell_does() {
    let of = format!("npm_{}", base62(36));
    for line in [
        format!("export TOKEN={of}"),
        format!("  export\tTOKEN = '{of}'  # of the robot"),
        format!("TOKEN={of}#not said"),
        format!("TOKEN=\t{of}"),
    ] {
        assert_eq!(key(&line), Some(found("TOKEN", &of, &line)), "{line}");
    }
    assert_eq!(name(&format!("export={of}")).as_deref(), Some("export"));
    for line in [format!("TOKEN=\"{of}'"), format!("TOKEN=\"{of}"), format!("TOKEN={of} more"), format!("9TOKEN={of}"), format!("MY-TOKEN={of}"), format!("{}={of}", "A".repeat(65)), format!("TOKEN: {of}"), format!("exportTOKEN {of}")] {
        assert_eq!(key(&line), None, "{line}");
    }
}

#[test]
fn leaves_a_name_value_line_alone_when_a_build_tool_publishes_that_name() {
    for name in ["NEXT_PUBLIC_FIREBASE_API_KEY", "VITE_GOOGLE_MAPS_KEY", "EXPO_PUBLIC_KEY", "NUXT_PUBLIC_A", "PUBLIC_A", "REACT_APP_A", "VUE_APP_A", "GATSBY_A", "STORYBOOK_A", "vite_a"] {
        assert_eq!(key(&format!("{name}={}", aiza())), None, "{name}");
    }
    assert!(key(&format!("MY_VITE_KEY={}", aiza())).is_some());
}

#[test]
fn leaves_prose_hashes_ids_links_code_and_unknown_shapes_alone() {
    for text in [
        "a7f3c9e1b2d4f6a8c0e2b4d6f8a0c2e4b6d8f0a2".to_owned(),
        "3f2b8c1e-9d4a-4b7e-8f6c-2a1d0e9b7c5f".to_owned(),
        "https://openrouter.ai/keys".to_owned(),
        format!("Here is my key: sk-or-v1-{}", hex(64)),
        format!("sk-or-v1-{0} sk-or-v1-{0}", hex(64)),
        "const key = process.env.OPENROUTER_API_KEY;".to_owned(),
        "sk-proj-this-is-the-name-of-a-very-long-project-slug".to_owned(),
        "sk-proj-My-Project-2024-backend-service-deployment-config".to_owned(),
        format!("sk-ant-api03-{}AA", &"My-Readable-Project-Name-2024-".repeat(4)[..93]),
        "sk_test_RunIntegrationSuiteV2Final".to_owned(),
        "hf_DownloadPretrainedWeightsV2Local12".to_owned(),
        format!("ghp_{}", "a".repeat(36)),
        format!("API_KEY={}", hex(40)),
        base62(48),
        String::new(),
        "Şu an kaç testin geçtiğini söyler misin?".to_owned(),
        format!("npm_{}é", base62(35)),
        // More than any line with a key says.
        format!("npm_{}{}#", base62(36), " ".repeat(500)),
    ] {
        assert_eq!(key(&text), None, "{text}");
    }
}

/// Nothing that is written down of a key says it.
#[test]
fn a_key_that_was_found_is_told_without_itself() {
    let of = format!("npm_{}", base62(36));
    assert_eq!(format!("{:?}", key(&of).unwrap()), "Found(NPM_TOKEN, 40 letters)");
}
