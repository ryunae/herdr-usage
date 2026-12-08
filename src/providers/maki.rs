//! maki: borrows other providers' subscriptions or API keys; no limits of its own.

use super::{Detect, Login, Simple};

pub static P: Simple = Simple {
    kind: "maki",
    name: "maki",
    detect: Detect {
        bins: &["maki"],
        dirs: &[".local/state/maki"],
        login: &[Login::File(".local/state/maki/auth")],
    },
    note: "maki uses other providers' plans; see those agents.",
};
