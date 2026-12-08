//! Qoder CLI: usage is only on the web (browser cookie). Where `/login` stores its token is
//! not documented, so login is inferred from the config dir or a personal access token.

use super::{Detect, Login, Simple};

pub static P: Simple = Simple {
    kind: "qodercli",
    name: "Qoder CLI",
    detect: Detect {
        bins: &["qodercli", "qoder"],
        dirs: &[],
        login: &[Login::Env("QODER_PERSONAL_ACCESS_TOKEN"), Login::File(".qoder")],
    },
    note: "Qoder shows usage only on its website.",
};
