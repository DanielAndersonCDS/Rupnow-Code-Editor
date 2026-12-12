//! Tab snippets (pure logic, no UI). Type a trigger at the start of a line and press Tab.
//!
//! Template syntax:  `\t` = one indent level, `\n` = new line (current indent is kept),
//! `$1`, `${2:text}` = tab stops visited in order with Tab, `$0` = final cursor position.
use crate::syntax::Lang;

pub struct Expansion {
    pub text: String,
    /// (start char, length) of every stop in the order they are visited (always at least one).
    pub stops: Vec<(usize, usize)>,
}

pub fn template(lang: Lang, word: &str) -> Option<&'static str> {
    let t = match (lang, word) {
        // ───── C ─────
        (Lang::C, "typedef") => "typedef struct {\n\t$1\n} ${2:Name};$0",
        (Lang::C, "struct") => "struct ${1:Name} {\n\t$2\n};$0",
        (Lang::C, "enum") => "typedef enum {\n\t$1\n} ${2:Name};$0",
        (Lang::C, "union") => "typedef union {\n\t$1\n} ${2:Name};$0",
        (Lang::C, "main") => "#include <stdio.h>\n\nint main(void) {\n\t$0\n\treturn 0;\n}",
        (Lang::C, "inc") => "#include <${1:stdio.h}>$0",
        (Lang::C, "def") => "#define ${1:NAME} ${2:value}$0",
        (Lang::C, "if") => "if (${1:cond}) {\n\t$2\n}$0",
        (Lang::C, "else") => "else {\n\t$1\n}$0",
        (Lang::C, "for") => "for (int i = 0; i < ${1:n}; i++) {\n\t$2\n}$0",
        (Lang::C, "while") => "while (${1:cond}) {\n\t$2\n}$0",
        (Lang::C, "switch") => "switch (${1:value}) {\ncase ${2:0}:\n\t$3\n\tbreak;\ndefault:\n\tbreak;\n}$0",
        (Lang::C, "printf") => "printf(\"${1:%d}\\n\", ${2:x});$0",
        (Lang::C, "fn") => "${1:int} ${2:name}(${3:void}) {\n\t$4\n}$0",
        // ───── C++ ─────
        (Lang::Cpp, "main") => "#include <iostream>\n\nint main() {\n\t$0\n\treturn 0;\n}",
        (Lang::Cpp, "inc") => "#include <${1:iostream}>$0",
        (Lang::Cpp, "class") => "class ${1:Name} {\npublic:\n\t$2\nprivate:\n\t$3\n};$0",
        (Lang::Cpp, "struct") => "struct ${1:Name} {\n\t$2\n};$0",
        (Lang::Cpp, "enum") => "enum class ${1:Name} {\n\t$2\n};$0",
        (Lang::Cpp, "ns") => "namespace ${1:name} {\n\t$0\n}",
        (Lang::Cpp, "tpl") => "template <typename ${1:T}>\n$0",
        (Lang::Cpp, "if") => "if (${1:cond}) {\n\t$2\n}$0",
        (Lang::Cpp, "for") => "for (int i = 0; i < ${1:n}; ++i) {\n\t$2\n}$0",
        (Lang::Cpp, "forr") => "for (auto& ${1:x} : ${2:container}) {\n\t$3\n}$0",
        (Lang::Cpp, "while") => "while (${1:cond}) {\n\t$2\n}$0",
        (Lang::Cpp, "cout") => "std::cout << ${1:x} << '\\n';$0",
        (Lang::Cpp, "vec") => "std::vector<${1:int}> ${2:v};$0",
        // ───── HolyC ─────
        (Lang::HolyC, "main") => "U0 Main()\n{\n\t$0\n}\nMain;",
        (Lang::HolyC, "print") => "\"${1:Hello}\\n\";$0",
        (Lang::HolyC, "class") => "class ${1:Name}\n{\n\t$2\n};$0",
        (Lang::HolyC, "for") => "for (I64 i = 0; i < ${1:n}; i++) {\n\t$2\n}$0",
        (Lang::HolyC, "if") => "if (${1:cond}) {\n\t$2\n}$0",
        (Lang::HolyC, "while") => "while (${1:cond}) {\n\t$2\n}$0",
        // ───── Markdown ─────
        (Lang::Markdown, "code") => "```${1:lang}\n$2\n```$0",
        (Lang::Markdown, "link") => "[${1:text}](${2:url})$0",
        (Lang::Markdown, "img") => "![${1:alt}](${2:path})$0",
        (Lang::Markdown, "table") => "| ${1:A} | ${2:B} |\n| --- | --- |\n| $3 | |$0",
        (Lang::Markdown, "task") => "- [ ] $0",
        // ───── Rust ─────
        (Lang::Rust, "main") => "fn main() {\n\t$0\n}",
        (Lang::Rust, "fn") => "fn ${1:name}($2) {\n\t$3\n}$0",
        (Lang::Rust, "pfn") => "pub fn ${1:name}($2) {\n\t$3\n}$0",
        (Lang::Rust, "struct") => "struct ${1:Name} {\n\t$2\n}$0",
        (Lang::Rust, "enum") => "enum ${1:Name} {\n\t$2\n}$0",
        (Lang::Rust, "impl") => "impl ${1:Type} {\n\t$2\n}$0",
        (Lang::Rust, "if") => "if ${1:cond} {\n\t$2\n}$0",
        (Lang::Rust, "for") => "for ${1:i} in ${2:0..n} {\n\t$3\n}$0",
        (Lang::Rust, "while") => "while ${1:cond} {\n\t$2\n}$0",
        (Lang::Rust, "match") => "match ${1:value} {\n\t${2:_} => $3,\n}$0",
        (Lang::Rust, "test") => "#[test]\nfn ${1:name}() {\n\t$2\n}$0",
        (Lang::Rust, "derive") => "#[derive(Debug, Clone)]$0",
        // ───── Python ─────
        (Lang::Python, "def") => "def ${1:name}($2):\n\t$3",
        (Lang::Python, "class") => "class ${1:Name}:\n\tdef __init__(self$2):\n\t\t$3",
        (Lang::Python, "main") => "def main():\n\t$1\n\n\nif __name__ == \"__main__\":\n\tmain()$0",
        (Lang::Python, "ifmain") => "if __name__ == \"__main__\":\n\t$0",
        (Lang::Python, "if") => "if ${1:cond}:\n\t$2",
        (Lang::Python, "for") => "for ${1:i} in ${2:range(n)}:\n\t$3",
        (Lang::Python, "while") => "while ${1:cond}:\n\t$2",
        (Lang::Python, "with") => "with ${1:open(path)} as ${2:f}:\n\t$3",
        (Lang::Python, "try") => "try:\n\t$1\nexcept ${2:Exception} as ${3:e}:\n\t$4",
        _ => return None,
    };
    Some(t)
}

/// Turn a template into text + tab stops. `indent` is the leading whitespace of the current line.
pub fn expand(tpl: &str, indent: &str, width: usize) -> Expansion {
    let pad = " ".repeat(width);
    let ch: Vec<char> = tpl.chars().collect();
    let mut out = String::new();
    let mut n_out = 0usize;
    let mut stops: Vec<(usize, usize, usize)> = Vec::new(); // (order, start, len)
    let mut i = 0;
    while i < ch.len() {
        let c = ch[i];
        if c == '$' && i + 1 < ch.len() && (ch[i + 1].is_ascii_digit() || ch[i + 1] == '{') {
            let mut j = i + 1;
            let braced = ch[j] == '{';
            if braced {
                j += 1;
            }
            let mut num = String::new();
            while j < ch.len() && ch[j].is_ascii_digit() {
                num.push(ch[j]);
                j += 1;
            }
            let mut ph = String::new();
            if braced {
                if j < ch.len() && ch[j] == ':' {
                    j += 1;
                    while j < ch.len() && ch[j] != '}' {
                        ph.push(ch[j]);
                        j += 1;
                    }
                }
                if j < ch.len() && ch[j] == '}' {
                    j += 1;
                }
            }
            let order = num.parse::<usize>().unwrap_or(0);
            let len = ph.chars().count();
            stops.push((if order == 0 { 99 } else { order }, n_out, len));
            out.push_str(&ph);
            n_out += len;
            i = j;
            continue;
        }
        match c {
            '\n' => {
                out.push('\n');
                out.push_str(indent);
                n_out += 1 + indent.chars().count();
            }
            '\t' => {
                out.push_str(&pad);
                n_out += width;
            }
            _ => {
                out.push(c);
                n_out += 1;
            }
        }
        i += 1;
    }
    stops.sort_by_key(|s| s.0);
    let mut v: Vec<(usize, usize)> = stops.iter().map(|s| (s.1, s.2)).collect();
    if v.is_empty() {
        v.push((n_out, 0));
    }
    Expansion { text: out, stops: v }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typedef_struct() {
        let e = expand(template(Lang::C, "typedef").unwrap(), "", 4);
        assert_eq!(e.text, "typedef struct {\n    \n} Name;");
        // first stop: inside the braces; then the Name placeholder; then the end
        assert_eq!(e.stops[0], (21, 0));
        assert_eq!(e.stops[1], (24, 4));
        assert_eq!(e.stops[2], (29, 0));
    }

    #[test]
    fn keeps_indent() {
        let e = expand("if ($1) {\n\t$2\n}", "  ", 2);
        assert_eq!(e.text, "if () {\n    \n  }");
    }

    #[test]
    fn unknown_trigger() {
        assert!(template(Lang::C, "banana").is_none());
        assert!(template(Lang::Text, "main").is_none());
    }
}
