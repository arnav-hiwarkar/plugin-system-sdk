use super::{Result, line, publish};
use craft_plugin_review::{Block, ControlKind, Op, Template, recipe::API};
use std::{fmt::Write, path::Path};

const PROGRAM: &str = r#"#include <cmath>
#include <iomanip>
#include <iostream>
#include <limits>
#include <locale>
#include <map>
#include <sstream>
#include <stdexcept>
#include <string>
#include <vector>

class Program {
public:
    class Wire {
        friend class Program;
        const Program* owner;
        std::size_t index;
        Wire(const Program* p, std::size_t i) : owner(p), index(i) {}
    };

private:
    std::vector<std::string> lines;
    std::map<std::string,std::string> layout;
    static std::string details(const std::string& name);
    static std::string number(float x) {
        if (!std::isfinite(x) || std::abs(x) > 65536.0f)
            throw std::invalid_argument("Invalid constant");
        std::ostringstream out;
        out.imbue(std::locale::classic());
        out << std::setprecision(std::numeric_limits<float>::max_digits10) << x;
        return out.str();
    }
    static std::string label(const std::string& s) {
        if (s.empty() || s.size() > 128) throw std::invalid_argument("Invalid label length");
        for (unsigned char c : s)
            if (c < 32 || c == '"' || c == '\\' || c == '|') throw std::invalid_argument("Invalid label");
        return s;
    }
    std::string ref(Wire v) const {
        if (v.owner != this || v.index >= lines.size()) throw std::invalid_argument("Foreign wire");
        return "v" + std::to_string(v.index);
    }
    Wire put(std::string expr) {
        if (lines.size() >= capacity) throw std::length_error("Program is full");
        auto i = lines.size();
        lines.push_back("v" + std::to_string(i) + " = " + expr);
        return Wire(this, i);
    }
public:
    Program() = default;
    Program(const Program&) = delete;
    Program& operator=(const Program&) = delete;
    Wire value(float x) { return put("value " + number(x)); }
    Wire vector(float x, float y, float z) { return put("vector " + number(x) + " " + number(y) + " " + number(z)); }
    Wire color(std::string name, float r, float g, float b) {
        return put("color " + number(r) + " " + number(g) + " " + number(b) + " " + label(name));
    }
    Wire slider(std::string name, float v, float lo, float hi) {
        return put("slider " + number(v) + " " + number(lo) + " " + number(hi) + " " + label(name));
    }
    Wire integer(std::string name, int v, int lo, int hi) {
        return put("integer " + number(v) + " " + number(lo) + " " + number(hi) + " " + label(name));
    }
    Wire toggle(std::string name, bool v) {
        return put(std::string(v ? "toggle 1 " : "toggle 0 ") + label(name));
    }
    Wire choice(std::string name, unsigned index, const std::vector<std::string>& choices) {
        if (choices.size() < 2 || choices.size() > 8 || index >= choices.size()) throw std::invalid_argument("Invalid choice");
        auto text = "choice " + std::to_string(index) + " " + label(name);
        for (const auto& option : choices) text += " | " + label(option);
        return put(text);
    }
    enum class View { Auto, Dial, Meter, Pad, Curve, Button, Segments };
    void panel(const std::string& name, View view, const std::string& tab = "",
               const std::string& group = "", bool compact = false) {
        static constexpr const char* views[] = {"auto","dial","meter","pad","curve","button","segments"};
        auto index = static_cast<unsigned>(view);
        if (index >= sizeof(views)/sizeof(*views)) throw std::invalid_argument("Invalid control view");
        if (layout.size() >= 32 && !layout.count(name)) throw std::length_error("The panel is full");
        label(name);
        std::string style = std::string("{\"view\":\"") + views[index] + "\"";
        if (!tab.empty()) style += ",\"tab\":\"" + label(tab) + "\"";
        if (!group.empty()) style += ",\"group\":\"" + label(group) + "\"";
        if (compact) style += ",\"compact\":true";
        layout[name] = style + details(name) + "}";
    }
    void emit(std::ostream& out, Wire output) const {
        ref(output);
        if (output.index + 1 != lines.size()) throw std::invalid_argument("The last wire must be the output");
        std::string text(prefix);
        for (std::size_t i = 0; i < lines.size(); ++i) {
            if (i != 0) text += ',';
            text += '"' + lines[i] + '"';
        }
        text += "]";
        if (!layout.empty()) {
            text += ",\"layout\":{";
            bool first = true;
            for (const auto& row : layout) {
                if (!first) text += ',';
                text += "\"" + row.first + "\":" + row.second;
                first = false;
            }
            text += "}";
        }
        text += "}\n";
        if (text.size() > 65536) throw std::length_error("Declaration exceeds 64 KiB");
        if (!(out << text)) throw std::runtime_error("Write failed");
    }
"#;

fn call(b: &Block) -> Result<String> {
    let [v, lo, hi] = b.value;
    let name = serde_json::to_string(&b.label)?;
    Ok(match b.op {
        Op::Value => format!("value({v:?}f)"),
        Op::Vector => format!("vector({v:?}f, {lo:?}f, {hi:?}f)"),
        Op::Color => format!("color({name}, {v:?}f, {lo:?}f, {hi:?}f)"),
        Op::Slider => match &b.kind {
            ControlKind::Continuous => format!("slider({name}, {v:?}f, {lo:?}f, {hi:?}f)"),
            ControlKind::Integer => format!("integer({name}, {}, {}, {})", v as i32, lo as i32, hi as i32),
            ControlKind::Toggle => format!("toggle({name}, {})", v != 0.0),
            ControlKind::Choice(names) => {
                let list = names.iter().map(serde_json::to_string).collect::<std::result::Result<Vec<_>, _>>()?.join(", ");
                format!("choice({name}, {}, {{{list}}})", v as usize)
            }
        },
        op => {
            let args = b.inputs[..op.ports().len()].iter().map(|i| format!("v{i}")).collect::<Vec<_>>().join(", ");
            format!("op_{}({args})", op.name())
        }
    })
}

pub(super) fn export(template: &str, id: &str) -> Result<()> {
    let mut draft = Template::named(template)?.create(id)?;
    let blocks = draft.blocks()?;
    let output = blocks.len().checked_sub(1).ok_or("Choose a template with a program, such as Trio or Crown.")?;
    draft.api = API;
    draft.program = None;
    draft.field = None;
    draft.sliders.clear();
    draft.colors.clear();
    let layout = std::mem::take(&mut draft.layout);
    let json = serde_json::to_string(&draft)?;
    let prefix = format!("{},\"program\":[", json.strip_suffix('}').ok_or("Invalid template.")?);
    let mut text = String::from(PROGRAM);
    writeln!(text, "    static constexpr std::size_t capacity = {};", Block::LIMIT)?;
    writeln!(text, "    static constexpr const char* prefix = {};", serde_json::to_string(&prefix)?)?;
    for &op in Op::ALL {
        if matches!(op, Op::Value | Op::Vector | Op::Color | Op::Slider) {
            continue;
        }
        let args = (0..op.ports().len()).map(|i| format!("Wire a{i}")).collect::<Vec<_>>().join(", ");
        let refs = (0..op.ports().len()).map(|i| format!(" + \" \" + ref(a{i})")).collect::<String>();
        let word = op.name();
        writeln!(text, "    Wire op_{word}({args}) {{ return put(std::string(\"{word}\"){refs}); }}")?;
    }
    text.push_str("};\n\nstd::string Program::details(const std::string& name) {\n    (void)name;\n");
    let mut panels = String::new();
    for (name, mut style) in layout {
        let label = serde_json::to_string(&name)?;
        writeln!(
            panels,
            "    p.panel({label}, Program::View::{:?}, {}, {}, {});",
            style.view,
            serde_json::to_string(&style.tab)?,
            serde_json::to_string(&style.group)?,
            style.compact
        )?;
        style.tab.clear();
        style.group.clear();
        style.compact = false;
        style.view = Default::default();
        let extra = serde_json::to_string(&style)?;
        if extra != "{}" {
            let members = format!(",{}", &extra[1..extra.len() - 1]);
            writeln!(text, "    if (name == {label}) return {};", serde_json::to_string(&members)?)?;
        }
    }
    text.push_str("    return {};\n}\n\nint main() try {\n    Program p;\n");
    for (i, b) in blocks.iter().enumerate() {
        writeln!(text, "    const auto v{i} = p.{};", call(b)?)?;
    }
    text.push_str(&panels);
    writeln!(text, "    p.emit(std::cout, v{output});")?;
    text.push_str("    return 0;\n} catch (const std::exception& e) {\n    std::cerr << e.what() << '\\n';\n    return 1;\n}\n");
    let path = format!("{id}.cpp");
    publish(Path::new(&path), text.as_bytes(), false)?;
    line(&format!("{path} generates JSON offline with C++17. Send its output to {id}.json, then use craft-ext pack {id}.json."))
}
