use comrak::{Options, markdown_to_html};

pub fn to_html(md: &str) -> String {
    // Raw HTML passthrough is disabled by default in comrak 0.51+ (opts.render.unsafe_ = false).
    // This means any raw HTML the LLM emits is escaped as text, preventing injection.
    let mut opts = Options::default();
    opts.extension.table = true;

    markdown_to_html(md, &opts)
}
