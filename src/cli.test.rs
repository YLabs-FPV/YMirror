use super::*;

fn parse(line: &str) -> Result<Command, String> {
    let args: Vec<String> = line.split_whitespace().map(String::from).collect();
    Command::parse(&args)
}

#[test]
fn bare_name_runs_with_the_defaults() {
    assert_eq!(parse(""), Ok(Command::Run(Options::default())));
}

#[test]
fn reads_each_option() {
    let Ok(Command::Run(options)) =
        parse("--input srt://x --senders 0.0.0.0:9 --port out.bin --fps 30 --once --trace")
    else {
        panic!("should parse");
    };
    assert_eq!(options.input.as_deref(), Some("srt://x"));
    assert_eq!(options.port, "out.bin");
    assert_eq!(options.fps, 30.0);
    assert_eq!(options.senders, "0.0.0.0:9");
    assert!(options.once);
    assert!(options.trace);
}

#[test]
fn help_wins_over_everything_else() {
    assert_eq!(parse("--once --help"), Ok(Command::Help));
}

#[test]
fn rejects_what_it_does_not_know() {
    assert!(parse("--warm 3").is_err());
    assert!(parse("--fps").is_err());
    assert!(parse("--fps fast").is_err());
    assert!(parse("--fps 0").is_err());
}
