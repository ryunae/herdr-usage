//! Pi coding agent: no plan limits of its own (usage belongs to the model provider).

use super::{Detect, Login, Simple};

pub static P: Simple = Simple {
    kind: "pi",
    name: "Pi",
    detect: Detect {
        bins: &["pi"],
        dirs: &[],
        login: &[Login::File(".pi/agent/auth.json")],
    },
    note: "Pi has no plan limits; usage belongs to the model provider.",
};
