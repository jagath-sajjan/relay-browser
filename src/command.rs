use url::Url;

use crate::{
    address,
    viewport::{self, Size},
};

pub const COMMANDS: &[(&str, &str)] = &[
    ("open", "Open a local URL"),
    ("viewport", "Set size or fit"),
    ("record", "Start recording"),
    ("stop", "Stop capture or replay"),
    ("replay", "Review destination"),
    ("step", "Run the next step"),
    ("pause", "Pause or resume"),
    ("save", "Review and save"),
    ("import", "Review a session file"),
    ("events", "Toggle timeline"),
    ("inspect", "Inspect page"),
    ("demo", "Open local sample"),
    ("help", "Browse commands"),
];

#[derive(Debug, PartialEq)]
pub enum Command {
    Address,
    Open(Url),
    Viewport,
    Resize(Option<Size>),
    Record,
    Stop,
    Replay(Option<String>),
    Step,
    Pause,
    Save,
    Import,
    Events,
    Inspect,
    Demo,
    Help,
}

pub fn parse(text: &str) -> Result<Command, &'static str> {
    let text = text
        .trim()
        .strip_prefix(':')
        .ok_or("Start a command with :")?;
    let (name, args) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
    let args = args.trim();
    match name {
        "open" if args.is_empty() => Ok(Command::Address),
        "open" => address::open(args).map(Command::Open),
        "viewport" if args.is_empty() => Ok(Command::Viewport),
        "viewport" => viewport::parse(args).map(Command::Resize),
        "record" if args.is_empty() => Ok(Command::Record),
        "stop" if args.is_empty() => Ok(Command::Stop),
        "replay" => Ok(Command::Replay((!args.is_empty()).then(|| args.to_owned()))),
        "step" if args.is_empty() => Ok(Command::Step),
        "pause" if args.is_empty() => Ok(Command::Pause),
        "save" if args.is_empty() => Ok(Command::Save),
        "import" if args.is_empty() => Ok(Command::Import),
        "events" if args.is_empty() => Ok(Command::Events),
        "inspect" if args.is_empty() => Ok(Command::Inspect),
        "demo" if args.is_empty() => Ok(Command::Demo),
        "help" if args.is_empty() => Ok(Command::Help),
        _ => Err("Unknown command or arguments. Try :help"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_are_explicit() {
        assert_eq!(parse(":open"), Ok(Command::Address));
        assert!(matches!(
            parse(":open localhost:4000/α"),
            Ok(Command::Open(_))
        ));
        assert!(parse("open localhost").is_err());
        assert!(parse(":help extra").is_err());
        for (name, _) in COMMANDS {
            assert!(parse(&format!(":{name}")).is_ok(), "{name}");
        }
    }
}
