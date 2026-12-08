//! Qwen Code: no usage API (quota appears only in a 402 response once exhausted).

use super::{Detect, Login, Simple};

pub static P: Simple = Simple {
    kind: "qwen",
    name: "Qwen Code",
    detect: Detect {
        bins: &["qwen"],
        dirs: &[],
        login: &[
            Login::Json(".qwen/subscription_credentials.json", &["tokens.access_token"]),
            Login::Json(".qwen/oauth_creds.json", &["access_token"]),
            Login::Env("DASHSCOPE_API_KEY"),
        ],
    },
    note: "Qwen Code has no usage API.",
};
