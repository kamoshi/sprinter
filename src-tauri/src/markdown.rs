use comrak::{markdown_to_html, Options};

pub fn to_html(md: &str) -> String {
    // Raw HTML passthrough is disabled by default in comrak 0.51+ (opts.render.unsafe_ = false).
    // This means any raw HTML the LLM emits is escaped as text, preventing injection.
    markdown_to_html(md, &Options::default())
}
