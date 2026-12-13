use thiserror::Error;

#[derive(Error, Debug)]
pub enum FlaggerError {
    #[error("Invalid Flag: {0}")]
    InvalidFlag(String),

    #[error("This flag does not take a value: {0}")]
    NotValueFlag(String),

    #[error("This flag requires a value: {0}")]
    MissingFlag(String),
}

/// A struct to pass valid flags to the parser.
///
/// flags: normal flags, basically like booleans.
/// valued_flags: flags that take a value after them, for example '--depth 1'
/// optional_flags: flags that try to take a value with them, but also work without
///
/// Optional flags will take the argument after them as it's value unless they are
/// the last argument, or the argument after them is another flag (starts with '-')
#[derive(PartialEq, Debug)]
pub struct Flagset {
    pub flags: Option<Vec<&'static str>>,
    pub value_flags: Option<Vec<&'static str>>,
    pub opt_flags: Option<Vec<&'static str>>,
}

impl Flagset {
    pub fn new_empty() -> Self {
        Self {
            flags: None,
            value_flags: None,
            opt_flags: None,
        }
    }

    pub fn add_flags(&mut self, new_flags: &'static [&str]) {
        self.flags.get_or_insert_default().extend(new_flags);
    }
    pub fn add_value_flags(&mut self, new_flags: &'static [&str]) {
        self.value_flags.get_or_insert_default().extend(new_flags);
    }
    pub fn add_opt_flags(&mut self, new_flags: &'static [&str]) {
        self.opt_flags.get_or_insert_default().extend(new_flags);
    }
}

/// flags: normal flags and optional flags that didn't get a value with them
/// valued_flags: tuple that contains the flag, and it's value
/// normal_str: strings that were in the arguments, strings that were the values
/// of optional or value flags are not contained here.
pub struct Arguments {
    pub flags: Option<Vec<String>>,
    pub value_flags: Option<Vec<(String, String)>>,
    pub normal_str: Option<Vec<String>>,
}

impl Arguments {
    fn new_empty() -> Self {
        Self {
            flags: None,
            value_flags: None,
            normal_str: None,
        }
    }

    /// Returns true when any of the given flag names was used as a plain flag.
    ///
    /// ```
    /// # use clikit::flagger::{parse_args, Arguments, Flagset};
    /// let args = parse_args(Flagset::new_empty(), Some(&["--help"])).unwrap();
    /// assert!(args.flag_used(&["h", "help"]));
    /// assert!(!args.flag_used(&["verbose"]));
    /// ```
    pub fn flag_used(&self, names: &[&str]) -> bool {
        self.flags
            .as_ref()
            .is_some_and(|flags| flags.iter().any(|flag| names.contains(&flag.as_str())))
    }

    /// Returns the value that was given to any of the given flag names.
    ///
    /// When the same flag was used multiple times, the value of the last one
    /// is returned. `None` means that the flag was not used at all, use
    /// [`Arguments::flag_opt_value`] for flags that can also be used without
    /// a value.
    pub fn flag_value(&self, names: &[&str]) -> Option<String> {
        self.value_flags.as_ref().and_then(|value_flags| {
            value_flags
                .iter()
                .rev()
                .find(|(flag, _)| names.contains(&flag.as_str()))
                .map(|(_, value)| value.clone())
        })
    }

    /// Returns the state of a flag that can be used with or without a value:
    ///
    /// * `None` - the flag was not used
    /// * `Some(None)` - the flag was used without a value
    /// * `Some(Some(value))` - the flag was used with a value
    pub fn flag_opt_value(&self, names: &[&str]) -> Option<Option<String>> {
        if let Some(value) = self.flag_value(names) {
            Some(Some(value))
        } else if self.flag_used(names) {
            Some(None)
        } else {
            None
        }
    }

    /// Returns the plain arguments, the ones that were not flags or values of
    /// flags, in the order they were given in.
    pub fn positionals(&self) -> Vec<String> {
        self.normal_str.clone().unwrap_or_default()
    }
}

/// A function to parse arguments, returns them as a struct with separate vectors
/// for normal flags, flags that take values and normal strings.
///
/// As a parameter requires  a Flagset struct that contains valid arguments, and
/// optionally a vector of custom arguments, instead of taking them from std::env
/// If all flags are to be accepted, all structs in the given Flagset struct
/// must be empty. If that is the case, all flags will be parsed and returned
/// as normal boolean-style flags
///
/// Returns a Result<Arguments> which is an error type if there was invalid flags
///
/// See [`FlagParse`] for a way of turning the parsed arguments into a struct
/// with one field per flag.
pub fn parse_args(input: Flagset, custom_args: Option<&[&str]>) -> Result<Arguments, FlaggerError> {
    let mut only_parse_as_normal = false;
    let input_args = match custom_args {
        Some(a) => a.iter().map(|s| s.to_string()).collect(),
        None => {
            // Get all arguments
            let mut args: Vec<String> = std::env::args().collect();

            // Remove the program name from arguments before returning
            args.remove(0);
            args
        }
    };

    let accept_all = input == Flagset::new_empty();
    let mut flags = Arguments::new_empty();

    // Check if a flag takes a value as a parameter
    let requires_value = |flag: &String, num: usize, had_value_with_equals: bool| -> bool {
        let Some(v_flags) = &input.value_flags else {
            return false;
        };

        if v_flags.contains(&flag.as_str()) {
            return true;
        }

        if let Some(o_flags) = &input.opt_flags
            && o_flags.contains(&flag.as_str())
        {
            if had_value_with_equals {
                return true;
            }
            if (num + 1) < input_args.len() && !input_args[num + 1].starts_with('-') {
                return true;
            }
        }

        false
    };

    // Handles a single flag, only returns an error when an invalid flag is given
    let mut handle_flag =
        |flag: String, value: Option<&str>, num: &mut usize| -> Result<(), FlaggerError> {
            if requires_value(&flag, *num, value.is_some()) {
                match value {
                    Some(v) => {
                        // Flag requires a value, and is of type --foo=bar
                        // so use given value
                        let new_flag = (flag, v.to_string());
                        flags
                            .value_flags
                            .get_or_insert_with(Vec::new)
                            .push(new_flag);
                        Ok(())
                    }
                    None => {
                        // Flag requires the next argument as its value, check that it is not
                        // the last argument before taking the value
                        if (*num + 1) < input_args.len() {
                            // Get the next argument to be the value for this flag
                            let new_flag = (flag, input_args[*num + 1].clone());
                            flags
                                .value_flags
                                .get_or_insert_with(Vec::new)
                                .push(new_flag);
                            *num += 1;
                            Ok(())
                        } else {
                            Err(FlaggerError::InvalidFlag(flag))
                        }
                    }
                }
            } else {
                match value {
                    Some(_) => Err(FlaggerError::NotValueFlag(flag)),
                    None => {
                        if accept_all {
                            flags.flags.get_or_insert_with(Vec::new).push(flag);
                            Ok(())
                        } else if let Some(i_flags) = &input.flags
                            && i_flags.contains(&flag.as_str())
                        {
                            flags.flags.get_or_insert_with(Vec::new).push(flag);
                            Ok(())
                        } else if let Some(i_flags) = &input.opt_flags
                            && i_flags.contains(&flag.as_str())
                        {
                            flags.flags.get_or_insert_with(Vec::new).push(flag);
                            Ok(())
                        } else {
                            Err(FlaggerError::InvalidFlag(flag))
                        }
                    }
                }
            }
        };

    let mut count = 0;
    while count < input_args.len() {
        if input_args[count] == "--" {
            only_parse_as_normal = true;
            count += 1;
            continue;
        }
        if only_parse_as_normal {
            flags
                .normal_str
                .get_or_insert_with(Vec::new)
                .push(input_args[count].to_owned());
        } else if input_args[count].contains('=') {
            if input_args[count].starts_with("--") {
                let flag_with_value = &input_args[count][2..];
                if let Some((flag, value)) = flag_with_value.split_once('=') {
                    handle_flag(flag.to_string(), Some(value), &mut count)?;
                }
            } else if input_args[count].starts_with('-') {
                let full_flag = &input_args[count][1..];
                if let Some(equals_pos) = full_flag.find('=') {
                    let last_flag_pos = equals_pos - 1;
                    // Handle flags that were not the last one as normal ones
                    // e.g. --abc=foo -> a and b as normal, c as c=foo
                    for i in 0..last_flag_pos {
                        if let Some(flag) = full_flag.chars().nth(i) {
                            handle_flag(flag.to_string(), None, &mut count)?;
                        }
                    }

                    // Handle the last character before the '='
                    // as the flag that takes the string after the '=' as its value
                    if let Some(val_flag) = full_flag.chars().nth(last_flag_pos)
                        && let Some((_, value)) = full_flag.split_once('=')
                    {
                        handle_flag(val_flag.to_string(), Some(value), &mut count)?;
                    }
                }
            } else {
                flags
                    .normal_str
                    .get_or_insert_with(Vec::new)
                    .push(input_args[count].to_owned());
            }
        } else {
            if input_args[count].starts_with("--") {
                let flag = &input_args[count][2..];
                handle_flag(flag.to_string(), None, &mut count)?;
            } else if input_args[count].starts_with('-') {
                let flag = &input_args[count][1..];
                for c in flag.chars() {
                    handle_flag(c.to_string(), None, &mut count)?;
                }
            } else {
                flags
                    .normal_str
                    .get_or_insert_with(Vec::new)
                    .push(input_args[count].to_owned());
            }
        }
        count += 1;
    }

    Ok(flags)
}

/// A struct that can be built from parsed command line arguments.
///
/// The trait is meant to be implemented with `#[derive(FlagParse)]`, where
/// every field of the struct stands for one flag
///
/// ```
/// use clikit::FlagParse;
///
/// #[derive(FlagParse, Debug)]
/// struct Args {
///     #[flag(short = 'h', long = "help")]
///     help: bool,
///
///     #[flag(short = 'v', long = "verbose")]
///     verbose: bool,
///
///     #[flag(short = 'o', long = "output")]
///     output: Option<String>,
///
///     #[flag(long = "color", optional_value)]
///     color: Option<Option<String>>,
///
///     #[positional]
///     files: Vec<String>,
/// }
///
/// let args = Args::parse_from(&["-v", "--output=out.txt", "a.txt", "--color"]).unwrap();
///
/// assert!(args.verbose);
/// assert!(!args.help);
/// assert_eq!(args.output.as_deref(), Some("out.txt"));
/// assert_eq!(args.color, Some(None));
/// assert_eq!(args.files, vec!["a.txt"]);
/// ```
pub trait FlagParse: Sized {
    /// The flags that this struct accepts, they are the valid arguments of
    /// [`parse_args`].
    fn flagset() -> Flagset;

    /// Builds the struct from arguments that were already parsed.
    fn from_args(args: &Arguments) -> Result<Self, FlaggerError>;

    /// Parses the arguments of the current process into the struct.
    ///
    /// The flag names of the struct decide which arguments are valid, unknown
    /// flags are an error.
    fn parse() -> Result<Self, FlaggerError> {
        let args = parse_args(Self::flagset(), None)?;
        Self::from_args(&args)
    }

    /// Parses the given arguments into the struct instead of using the ones
    /// of the current process.
    fn parse_from(args: &[&str]) -> Result<Self, FlaggerError> {
        let args = parse_args(Self::flagset(), Some(args))?;
        Self::from_args(&args)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cli() -> Flagset {
        Flagset {
            flags: Some(vec!["h", "help", "foo", "a", "b"]),
            value_flags: Some(vec!["bar", "bat", "c"]),
            opt_flags: Some(vec!["baz"]),
        }
    }

    #[test]
    fn only_normal_strings() {
        let parsed = parse_args(cli(), Some(&["foobarbaz"])).unwrap();
        assert_eq!(parsed.normal_str, Some(vec!["foobarbaz".to_string()]));
        assert!(parsed.flags.is_none());
        assert!(parsed.value_flags.is_none());
    }

    #[test]
    fn bool_flags() {
        let long = parse_args(cli(), Some(&["--help", "--foo"])).unwrap();
        assert!(long.value_flags.is_none());
        assert!(long.normal_str.is_none());
        assert_eq!(
            long.flags,
            Some(Vec::from(["help", "foo"].map(String::from)))
        );

        let short = parse_args(cli(), Some(&["-h"])).unwrap();
        assert_eq!(short.flags, Some(vec!["h".to_string()]));
        assert!(short.value_flags.is_none());
        assert!(short.normal_str.is_none());
    }

    #[test]
    fn character_mixed() {
        let parsed = parse_args(cli(), Some(&["-abc", "foo"])).unwrap();
        assert!(parsed.normal_str.is_none());
        assert_eq!(parsed.flags, Some(vec!["a".to_string(), "b".to_string()]));
        assert_eq!(
            parsed.value_flags,
            Some(vec![("c".to_string(), "foo".to_string())])
        )
    }

    #[test]
    fn value_flag_with_value_separated() {
        let key = "secret";
        let parsed = parse_args(cli(), Some(&["--bar", key, "--bat", key])).unwrap();
        assert_eq!(
            parsed.value_flags,
            Some(vec![
                ("bar".to_string(), key.to_string()),
                ("bat".to_string(), key.to_string())
            ])
        );
        assert!(parsed.normal_str.is_none());
        assert!(parsed.flags.is_none());
    }

    #[test]
    fn value_flag_with_equal_sign() {
        let parsed = parse_args(cli(), Some(&["--bar=secret"])).unwrap();
        assert_eq!(
            parsed.value_flags,
            Some(vec![("bar".to_string(), "secret".to_string())])
        );
        assert!(parsed.normal_str.is_none());
        assert!(parsed.flags.is_none());
    }

    #[test]
    fn valued_flag_without_value_is_an_error() {
        assert!(parse_args(cli(), Some(&["--bar"])).is_err());
    }

    #[test]
    fn unknown_flag_is_an_error() {
        assert!(parse_args(cli(), Some(&["--nope"])).is_err());
    }

    #[test]
    fn double_dash_stops_flag_parsing() {
        let parsed = parse_args(cli(), Some(&["--", "--help", "--bar"])).unwrap();
        assert!(parsed.flags.is_none());
        assert!(parsed.value_flags.is_none());
        assert_eq!(
            parsed.normal_str,
            Some(Vec::from(["--help", "--bar"].map(String::from)))
        );
    }

    #[test]
    fn optional_flag_takes_the_next_value_when_present() {
        let parsed = parse_args(cli(), Some(&["--baz", "1"])).unwrap();
        assert!(parsed.flags.is_none());
        assert!(parsed.normal_str.is_none());
        assert_eq!(
            parsed.value_flags,
            Some(vec![("baz".to_string(), "1".to_string())])
        );
    }

    #[test]
    fn optional_flag_works_as_a_boolean_when_last() {
        let parsed = parse_args(cli(), Some(&["--baz"])).unwrap();
        assert!(parsed.normal_str.is_none());
        assert!(parsed.value_flags.is_none());
        assert_eq!(parsed.flags, Some(vec!["baz".to_string()]));
    }

    #[test]
    fn optional_flag_with_equal_sign() {
        let parsed = parse_args(cli(), Some(&["--baz=foo"])).unwrap();
        assert!(parsed.flags.is_none());
        assert!(parsed.normal_str.is_none());
        assert_eq!(
            parsed.value_flags,
            Some(vec![("baz".to_string(), "foo".to_string())])
        );
    }

    #[test]
    fn empty_flagset_accepts_any_flag() {
        let parsed = parse_args(Flagset::new_empty(), Some(&["--whatever"])).unwrap();
        assert_eq!(parsed.flags, Some(vec!["whatever".to_string()]));
    }

    #[test]
    fn unknown_short_flag_is_an_error() {
        assert!(parse_args(cli(), Some(&["-z"])).is_err());
        assert!(parse_args(cli(), Some(&["-hz"])).is_err());
    }

    #[test]
    fn value_flag_with_empty_equal_value_is_accepted() {
        let parsed = parse_args(cli(), Some(&["--bar="])).unwrap();
        assert_eq!(
            parsed.value_flags,
            Some(vec![("bar".to_string(), String::new())])
        );
    }

    #[test]
    fn boolean_flag_with_value_is_an_error() {
        assert!(parse_args(cli(), Some(&["--help=1"])).is_err());
        assert!(parse_args(cli(), Some(&["-h=1"])).is_err());
    }

    #[test]
    fn optional_flag_followed_by_another_flag_is_a_boolean() {
        let parsed = parse_args(cli(), Some(&["--baz", "--foo"])).unwrap();
        assert_eq!(
            parsed.flags,
            Some(vec!["baz".to_string(), "foo".to_string()])
        );
        assert!(parsed.value_flags.is_none());
    }

    #[test]
    fn optional_flag_followed_by_a_value_flag_is_a_boolean() {
        let parsed = parse_args(cli(), Some(&["--baz", "--bar", "x"])).unwrap();
        assert_eq!(parsed.flags, Some(vec!["baz".to_string()]));
        assert_eq!(
            parsed.value_flags,
            Some(vec![("bar".to_string(), "x".to_string())])
        );
    }

    #[test]
    fn plain_strings_are_kept_in_order() {
        let parsed = parse_args(cli(), Some(&["ensimmäinen", "--foo", "toinen"])).unwrap();
        assert_eq!(
            parsed.normal_str,
            Some(vec!["ensimmäinen".to_string(), "toinen".to_string()])
        );
        assert_eq!(parsed.flags, Some(vec!["foo".to_string()]));
    }

    #[test]
    fn value_flag_value_is_not_collected_as_a_normal_string() {
        let parsed = parse_args(cli(), Some(&["--bar", "arvo", "teksti"])).unwrap();
        assert_eq!(
            parsed.value_flags,
            Some(vec![("bar".to_string(), "arvo".to_string())])
        );
        assert_eq!(parsed.normal_str, Some(vec!["teksti".to_string()]));
    }

    #[test]
    fn everything_mixed() {
        let parsed = parse_args(
            cli(),
            Some(&["-abc=foo", "--foo", "--bar", "asdf", "--baz", "-h", "hello"]),
        )
        .unwrap();
        assert_eq!(
            parsed.flags,
            Some(Vec::from(["a", "b", "foo", "baz", "h"].map(String::from)))
        );
        assert_eq!(
            parsed.value_flags,
            Some(vec![
                ("c".to_string(), "foo".to_string()),
                ("bar".to_string(), "asdf".to_string())
            ])
        );
        assert_eq!(parsed.normal_str, Some(vec!["hello".to_string()]))
    }

    #[test]
    fn arguments_are_read_from_the_environment_when_no_custom_args_are_given() {
        let parsed = parse_args(Flagset::new_empty(), None);
        assert!(parsed.is_ok());
    }

    #[test]
    fn a_string_with_an_equals_sign_is_not_a_flag_without_a_dash_prefix() {
        let parsed = parse_args(Flagset::new_empty(), Some(&["teksti=x"])).unwrap();
        assert_eq!(parsed.normal_str, Some(vec!["teksti=x".to_string()]));
        assert!(parsed.flags.is_none());
        assert!(parsed.value_flags.is_none());
    }

    #[test]
    fn requires_value_skips_optional_flags_when_none_are_declared() {
        let flags = Flagset {
            flags: None,
            value_flags: Some(vec!["bar"]),
            opt_flags: None,
        };
        assert!(parse_args(flags, Some(&["--muu"])).is_err());
    }

    #[test]
    fn multibyte_characters_in_a_dash_cluster_do_not_break_the_parsing() {
        let parsed = parse_args(Flagset::new_empty(), Some(&["-ääää=x"]));
        assert!(parsed.is_ok());
    }

    #[test]
    fn flagset_add_flags() {
        let wanted = Flagset {
            flags: Some(vec!["foo", "a"]),
            value_flags: Some(vec!["bar", "b"]),
            opt_flags: Some(vec!["baz", "bat", "c"]),
        };

        let mut flags = Flagset::new_empty();
        flags.add_flags(&["foo"]);
        flags.add_flags(&["a"]);
        flags.add_value_flags(&["bar", "b"]);
        flags.add_opt_flags(&["baz", "bat"]);
        flags.add_opt_flags(&["c"]);
        assert_eq!(flags, wanted)
    }

    #[test]
    fn flag_used_and_flag_value() {
        let parsed = parse_args(cli(), Some(&["-h", "--bar", "arvo", "teksti"])).unwrap();

        assert!(parsed.flag_used(&["h", "help"]));
        assert!(!parsed.flag_used(&["foo"]));

        assert_eq!(parsed.flag_value(&["bar"]).as_deref(), Some("arvo"));
        assert_eq!(parsed.flag_value(&["baz"]), None);

        assert_eq!(parsed.flag_opt_value(&["baz"]), None);
        assert_eq!(parsed.positionals(), vec!["teksti".to_string()]);
    }

    #[test]
    fn flag_value_returns_the_value_of_the_last_use() {
        let parsed = parse_args(cli(), Some(&["--bar", "1", "--bar", "2"])).unwrap();
        assert_eq!(parsed.flag_value(&["bar"]).as_deref(), Some("2"));
    }

    #[test]
    fn flag_opt_value_tells_values_and_plain_usage_apart() {
        let with_value = parse_args(cli(), Some(&["--baz=foo"])).unwrap();
        assert_eq!(
            with_value.flag_opt_value(&["baz"]),
            Some(Some("foo".to_string()))
        );

        let without_value = parse_args(cli(), Some(&["--baz"])).unwrap();
        assert_eq!(without_value.flag_opt_value(&["baz"]), Some(None));
    }
}
