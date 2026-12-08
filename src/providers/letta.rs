//! Letta Code: reports a credit balance, not a limit. `letta usage` refreshes and rewrites
//! tokens, so it is never run.

use super::{Detect, Login, Simple};

pub static P: Simple = Simple {
    kind: "letta",
    name: "Letta Code",
    detect: Detect {
        bins: &["letta"],
        dirs: &[],
        login: &[
            Login::Keychain("letta-code"),
            Login::Json(".letta/settings.json", &["env.LETTA_API_KEY", "refreshToken"]),
            Login::Env("LETTA_API_KEY"),
        ],
    },
    note: "Letta reports a credit balance, not a usage limit.",
};
