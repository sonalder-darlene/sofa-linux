//! Command-line options.

/// The program's name, as it is installed and as its messages name it.
pub const PROGRAM: &str = "sofa-tv-browser";

/// What `--help` prints. The man page and the shell completions list the same options (a test compares them).
pub const USAGE: &str = "\
Usage: sofa-tv-browser [OPTION]... [ADDRESS]

Browse the web on a TV with a remote. Opens ADDRESS (a web address, a file: URL, or
words to search for), or the start page. While Sofa runs, another launch hands its
ADDRESS to the Sofa already running, which opens it in a new tab.

Options:
      --windowed   start in a window instead of full screen
      --app ID     open the web app ID (one added with Add as app) in a window of
                   its own, with its own cookies and site data
      --check      print what this build can play (codecs, DRM) and exit
      --fetch URL  fetch the file at URL the way Sofa fetches its own files (filter
                   lists and the like), say what came back, and exit
  -h, --help       print this help and exit
  -V, --version    print the version and exit

An ADDRESS that starts with a dash goes after \"--\".";

/// What `--version` prints: the program's name and its version, the form tools that read it expect.
#[must_use]
pub fn version_line() -> String {
    format!("{PROGRAM} {}", env!("CARGO_PKG_VERSION"))
}

/// What goes to standard error when the command line can't be read: the reason and where the help is, not the
/// whole help.
#[must_use]
pub fn usage_error(reason: &str) -> String {
    format!("{PROGRAM}: {reason}\nTry '{PROGRAM} --help' for more information.")
}

/// What the run is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// The browser.
    Browse,
    /// `--check`: report and exit.
    Check,
    /// `--fetch URL`: fetch one file (the address is in `start`), report and exit.
    Fetch,
    /// `--help`.
    Help,
    /// `--version`.
    Version,
}

/// The parsed command line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    /// What to do.
    pub mode: Mode,
    /// Start in a window instead of full screen.
    pub windowed: bool,
    /// What to open at start.
    pub start: Option<String>,
    /// The web app to run (`--app ID`).
    pub app: Option<String>,
}

impl Options {
    /// Reads the arguments that follow the program name.
    ///
    /// # Errors
    ///
    /// An unknown option, or more than one address.
    pub fn parse<I>(args: I) -> Result<Self, String>
    where
        I: IntoIterator<Item = String>,
    {
        let mut options = Self { mode: Mode::Browse, windowed: false, start: None, app: None };
        let mut only_addresses = false;
        let mut wants_app = false;
        for arg in args {
            if wants_app {
                options.app = Some(arg);
                wants_app = false;
            } else if !only_addresses && arg.starts_with('-') {
                match arg.as_str() {
                    "--" => only_addresses = true,
                    "--windowed" => options.windowed = true,
                    "--app" => wants_app = true,
                    "--check" => options.mode = Mode::Check,
                    "--fetch" => options.mode = Mode::Fetch,
                    "-V" | "--version" => options.mode = Mode::Version,
                    "-h" | "--help" => options.mode = Mode::Help,
                    _ => return Err(format!("unknown option '{arg}'")),
                }
            } else if options.start.is_some() {
                return Err("only one address can be opened at start".to_owned());
            } else {
                options.start = Some(arg);
            }
        }
        if wants_app {
            return Err("--app needs the id of a web app".to_owned());
        }
        if options.app.is_some() && (options.start.is_some() || options.mode != Mode::Browse) {
            return Err("--app opens a web app and nothing else".to_owned());
        }
        if options.mode == Mode::Fetch && options.start.is_none() {
            return Err("--fetch needs the address of a file".to_owned());
        }
        Ok(options)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Options, String> {
        Options::parse(args.iter().map(|s| (*s).to_owned()))
    }

    #[test]
    fn no_arguments_browse_full_screen() {
        assert_eq!(parse(&[]), Ok(Options { mode: Mode::Browse, windowed: false, start: None, app: None }));
    }

    #[test]
    fn options_and_an_address_are_read() {
        let options = parse(&["--windowed", "example.com"]).expect("valid arguments");
        assert!(options.windowed);
        assert_eq!(options.start.as_deref(), Some("example.com"));
        assert_eq!(parse(&["--check"]).map(|o| o.mode), Ok(Mode::Check));
        assert_eq!(parse(&["-h"]).map(|o| o.mode), Ok(Mode::Help));
    }

    #[test]
    fn a_dash_address_needs_the_separator() {
        assert!(parse(&["-x"]).is_err());
        assert_eq!(parse(&["--", "-x"]).map(|o| o.start), Ok(Some("-x".to_owned())));
    }

    #[test]
    fn fetch_takes_one_address() {
        let options = parse(&["--fetch", "https://example.com/list.txt"]).expect("valid arguments");
        assert_eq!(options.mode, Mode::Fetch);
        assert_eq!(options.start.as_deref(), Some("https://example.com/list.txt"));
        assert!(parse(&["--fetch"]).is_err());
    }

    #[test]
    fn app_takes_one_id_and_nothing_else() {
        let options = parse(&["--windowed", "--app", "example_com"]).expect("valid arguments");
        assert_eq!(options.app.as_deref(), Some("example_com"));
        assert!(options.windowed && options.start.is_none());
        assert!(parse(&["--app"]).is_err());
        assert!(parse(&["--app", "x", "example.com"]).is_err());
        assert!(parse(&["--app", "x", "--check"]).is_err());
    }

    #[test]
    fn two_addresses_are_refused() {
        assert!(parse(&["a.com", "b.com"]).is_err());
    }

    #[test]
    fn version_has_a_short_and_a_long_form() {
        assert_eq!(parse(&["-V"]).map(|o| o.mode), Ok(Mode::Version));
        assert_eq!(parse(&["--version"]).map(|o| o.mode), Ok(Mode::Version));
        // The name as installed, a space, then a version that starts with a number.
        let line = version_line();
        let version = line.strip_prefix("sofa-tv-browser ");
        assert!(version.is_some_and(|v| v.starts_with(|c: char| c.is_ascii_digit())), "{line}");
    }

    #[test]
    fn every_option_read_is_in_the_help() {
        assert!(USAGE.contains("--app ID"), "--app is in the help");
        for option in ["--windowed", "--check", "-h", "--help", "-V", "--version"] {
            assert!(parse(&[option]).is_ok(), "{option} is read");
            assert!(USAGE.contains(option), "{option} is in the help");
        }
    }

    #[test]
    fn a_usage_error_names_the_program_and_the_help() {
        let message = usage_error("unknown option '-x'");
        assert_eq!(message, "sofa-tv-browser: unknown option '-x'\nTry 'sofa-tv-browser --help' for more information.");
    }
}
