//! Mastra Code: `/cost` shows tokens and cost only; no limit API.

use super::{Detect, Login, Simple};

pub static P: Simple = Simple {
    kind: "mastracode",
    name: "Mastra Code",
    detect: Detect {
        bins: &["mastracode"],
        dirs: &["Library/Application Support/mastracode"],
        login: &[Login::File("Library/Application Support/mastracode/auth.json")],
    },
    note: "Mastra Code exposes no usage limits.",
};
