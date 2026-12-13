use clikit::FlagParse;
use clikit::flagger::{FlaggerError, parse_args};

#[derive(FlagParse, Debug, PartialEq)]
struct Args {
    #[flag(short = 'h', long = "help")]
    help: bool,

    #[flag(short = 'v', long = "verbose")]
    verbose: bool,

    #[flag(short = 'o', long = "output")]
    output: Option<String>,

    #[flag(long = "color", optional_value)]
    color: Option<Option<String>>,

    #[positional]
    files: Vec<String>,
}

#[derive(FlagParse, Debug)]
struct Required {
    #[flag(long = "out")]
    out: String,
}

#[derive(FlagParse, Debug)]
struct OnlyFiles {
    #[positional]
    files: Vec<String>,
}

#[test]
fn no_arguments_gives_the_default_values() {
    let args = Args::parse_from(&[]).unwrap();
    assert_eq!(
        args,
        Args {
            help: false,
            verbose: false,
            output: None,
            color: None,
            files: Vec::new(),
        }
    );
}

#[test]
fn bool_flags_are_set_with_the_short_and_the_long_name() {
    assert!(Args::parse_from(&["--help"]).unwrap().help);
    assert!(Args::parse_from(&["-h"]).unwrap().help);
    assert!(!Args::parse_from(&["--help"]).unwrap().verbose);
}

#[test]
fn short_flags_can_be_clustered() {
    let args = Args::parse_from(&["-hv"]).unwrap();
    assert!(args.help);
    assert!(args.verbose);
}

#[test]
fn value_flags_are_parsed_with_and_without_an_equals_sign() {
    assert_eq!(
        Args::parse_from(&["--output", "out.txt"]).unwrap().output,
        Some("out.txt".to_string())
    );
    assert_eq!(
        Args::parse_from(&["--output=out.txt"]).unwrap().output,
        Some("out.txt".to_string())
    );
    assert_eq!(
        Args::parse_from(&["-o", "out.txt"]).unwrap().output,
        Some("out.txt".to_string())
    );
    assert_eq!(
        Args::parse_from(&["-o=out.txt"]).unwrap().output,
        Some("out.txt".to_string())
    );
    assert_eq!(Args::parse_from(&[]).unwrap().output, None);
}

#[test]
fn value_flags_that_are_not_given_have_no_value() {
    assert!(Args::parse_from(&["--output"]).is_err());
}

#[test]
fn optional_value_flags_distinguish_missing_and_present_values() {
    assert_eq!(Args::parse_from(&["--color"]).unwrap().color, Some(None));
    assert_eq!(
        Args::parse_from(&["--color=always"]).unwrap().color,
        Some(Some("always".to_string()))
    );
    assert_eq!(
        Args::parse_from(&["--color", "never"]).unwrap().color,
        Some(Some("never".to_string()))
    );
    assert_eq!(Args::parse_from(&[]).unwrap().color, None);
}

#[test]
fn positional_arguments_are_collected_in_order() {
    let args = Args::parse_from(&["first", "--help", "second"]).unwrap();
    assert!(args.help);
    assert_eq!(args.files, vec!["first", "second"]);
}

#[test]
fn unknown_flags_are_an_error() {
    assert!(Args::parse_from(&["--nope"]).is_err());
    assert!(Args::parse_from(&["-z"]).is_err());
}

#[test]
fn a_required_value_flag_has_to_be_given() {
    let err = Required::parse_from(&[]).unwrap_err();
    assert!(matches!(err, FlaggerError::MissingFlag(name) if name == "out"));

    assert_eq!(Required::parse_from(&["--out", "x"]).unwrap().out, "x");
}

#[test]
fn a_struct_of_only_positionals_collects_the_plain_arguments() {
    // a struct without flags declares an empty flagset, which makes the
    // parser accept every flag
    assert_eq!(OnlyFiles::flagset(), clikit::flagger::Flagset::new_empty());

    let args = OnlyFiles::parse_from(&["a", "b"]).unwrap();
    assert_eq!(args.files, vec!["a", "b"]);
}

#[test]
fn the_derived_flagset_contains_every_declared_flag() {
    let set = Args::flagset();
    assert_eq!(set.flags, Some(vec!["h", "help", "v", "verbose"]));
    assert_eq!(set.value_flags, Some(vec!["o", "output"]));
    assert_eq!(set.opt_flags, Some(vec!["color"]));
}

#[test]
fn from_args_works_with_already_parsed_arguments() {
    let parsed = parse_args(Args::flagset(), Some(&["-v", "file.txt"])).unwrap();
    let args = Args::from_args(&parsed).unwrap();
    assert!(args.verbose);
    assert!(!args.help);
    assert_eq!(args.files, vec!["file.txt"]);
}
