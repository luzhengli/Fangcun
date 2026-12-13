//! JSONC（允许 `//`、`/* */` 注释与尾逗号的 JSON）的只读解析与保注释原位编辑（护栏 B）。
//!
//! 严禁把含注释的配置文件先剥离注释再用 `serde_json::to_string_pretty` 重写，
//! 否则会静默摧毁用户的手写注释。本模块基于字节跨度（span）对原文本做外科手术式修补，
//! 并通过语义往返校验（`parse_value(&patched) == Ok(updated)`）确保绝不损坏结构；
//! 无法安全保注释编辑时返回 `Err`，由调用方拒写并向用户发出警告。

use std::ops::Range;

use serde_json::{Map, Value};

/// 解析 JSON 或 JSONC（支持 `//`、`/* */` 注释与尾逗号）为 [`serde_json::Value`]。
pub fn parse_value(text: &str) -> std::result::Result<Value, String> {
    if text.trim().is_empty() {
        return Ok(Value::Object(Map::new()));
    }
    let stripped = strip_jsonc(text)?;
    serde_json::from_str(&stripped).map_err(|e| e.to_string())
}

/// 扫描从 `quote_pos`（必须是 `b'"'`）开始的 JSON 字符串，返回闭合引号之后的字节偏移。
/// 正确处理末尾反斜杠截断与多字节 UTF-8 字符，绝不越界 panic（B13）。
fn scan_json_string(text: &str, quote_pos: usize) -> std::result::Result<usize, String> {
    let bytes = text.as_bytes();
    let mut i = quote_pos + 1;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'\\' {
            if i + 1 >= bytes.len() {
                return Err("JSONC 字符串转义不完整（输入意外截断）".to_owned());
            }
            let next_ch = text[i + 1..]
                .chars()
                .next()
                .ok_or_else(|| "JSONC 字符串转义不完整".to_owned())?;
            i += 1 + next_ch.len_utf8();
            continue;
        }
        if b == b'"' {
            return Ok(i + 1);
        }
        let ch = text[i..]
            .chars()
            .next()
            .ok_or_else(|| "JSONC 无效 UTF-8".to_owned())?;
        i += ch.len_utf8();
    }
    Err("JSONC 字符串未闭合".to_owned())
}

/// 文本中在字符串字面量之外是否包含 `//` 或 `/* */` 注释。
pub fn has_comments(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        match b {
            b'"' => match scan_json_string(text, i) {
                Ok(next) => i = next,
                Err(_) => return false,
            },
            b'/' if i + 1 < bytes.len() && (bytes[i + 1] == b'/' || bytes[i + 1] == b'*') => {
                return true;
            }
            _ => {
                i += text[i..].chars().next().map_or(1, char::len_utf8);
            }
        }
    }
    false
}

/// 文本中是否包含 JSONC 扩展语法（`//`、`/* */` 注释或尾逗号）。
pub fn has_comments_or_trailing_commas(text: &str) -> bool {
    if has_comments(text) {
        return true;
    }
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'"' {
            match scan_json_string(text, i) {
                Ok(next) => i = next,
                Err(_) => return false,
            }
            continue;
        }
        if b == b',' {
            let mut j = i + 1;
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j < bytes.len() && matches!(bytes[j], b'}' | b']') {
                return true;
            }
        }
        i += text[i..].chars().next().map_or(1, char::len_utf8);
    }
    false
}

/// 在保留 `original` 全部注释的前提下把语义内容更新为 `updated`。
///
/// - 无论是否含注释，都会递归校验原文件不含重复键（B14），防止静默折叠数据。
/// - 如果 `original` 为空或不含注释与尾逗号，退回到标准 `serde_json::to_string_pretty`（末尾换行）。
/// - 如果 `original` 含注释或尾逗号，按字节跨度只修改真正变化的对象成员与字符串数组元素，
///   其余键、格式与注释逐字节保留；若被修改的非字符串数组/值内部含无法无损保留的注释则拒写（B14）；
///   修改后做语义往返核对，校验失败时返回 `Err` 拒绝覆盖。
pub fn render_preserving_comments(
    original: &str,
    updated: &Value,
) -> std::result::Result<String, String> {
    if original.trim().is_empty() {
        let mut out = serde_json::to_string_pretty(updated).map_err(|e| e.to_string())?;
        out.push('\n');
        return Ok(out);
    }

    // 始终通过 CST 解析原文本，递归拒绝重复键（B14）。
    let tokens = tokenize(original)?;
    let mut parser = Parser {
        src: original,
        tokens: &tokens,
        pos: 0,
    };
    let root = parser.parse_value()?;
    if parser.pos != tokens.len() {
        return Err("JSONC 文件末尾有多余内容，无法保注释编辑".to_owned());
    }

    if root.value == *updated {
        return Ok(original.to_owned());
    }

    if !has_comments_or_trailing_commas(original) {
        let mut out = serde_json::to_string_pretty(updated).map_err(|e| e.to_string())?;
        out.push('\n');
        return Ok(out);
    }

    let mut edits: Vec<TextEdit> = Vec::new();
    diff_node(original, &root, updated, &mut edits)?;

    let patched = apply_edits(original, edits)?;
    let reparsed = parse_value(&patched)
        .map_err(|e| format!("保注释编辑后的 JSONC 无法解析，已拒绝覆盖（{e}）"))?;
    if reparsed != *updated {
        return Err("保注释编辑后的语义与目标配置不一致，已拒绝覆盖".to_owned());
    }
    Ok(patched)
}

/// 剥离 JSONC 注释与尾逗号，输出标准 JSON 文本。保留换行符以保持行号对应。
pub fn strip_jsonc(text: &str) -> std::result::Result<String, String> {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'"' {
            let next = scan_json_string(text, i)?;
            out.push_str(&text[i..next]);
            i = next;
            continue;
        }
        if b == b'/' && i + 1 < bytes.len() {
            if bytes[i + 1] == b'/' {
                i += 2;
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
                continue;
            }
            if bytes[i + 1] == b'*' {
                i += 2;
                let mut closed = false;
                while i + 1 < bytes.len() {
                    if bytes[i] == b'*' && bytes[i + 1] == b'/' {
                        i += 2;
                        closed = true;
                        break;
                    }
                    if bytes[i] == b'\n' {
                        out.push('\n');
                    }
                    i += 1;
                }
                if !closed {
                    return Err("JSONC 块注释 /* 未闭合".to_owned());
                }
                continue;
            }
        }
        if b == b',' {
            // 往前跳过空白与注释；若紧接着 `}` 或 `]`，则是尾逗号，省略。
            let next = skip_trivia(bytes, i + 1)?;
            if next < bytes.len() && matches!(bytes[next], b'}' | b']') {
                i += 1;
                continue;
            }
        }
        let ch = text[i..].chars().next().ok_or("无效 UTF-8")?;
        out.push(ch);
        i += ch.len_utf8();
    }
    Ok(out)
}

fn skip_trivia(bytes: &[u8], mut i: usize) -> std::result::Result<usize, String> {
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if b == b'/' && i + 1 < bytes.len() {
            if bytes[i + 1] == b'/' {
                i += 2;
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
                continue;
            }
            if bytes[i + 1] == b'*' {
                i += 2;
                let mut closed = false;
                while i + 1 < bytes.len() {
                    if bytes[i] == b'*' && bytes[i + 1] == b'/' {
                        i += 2;
                        closed = true;
                        break;
                    }
                    i += 1;
                }
                if !closed {
                    return Err("JSONC 块注释 /* 未闭合".to_owned());
                }
                continue;
            }
        }
        break;
    }
    Ok(i)
}

// ───────────── 带字节跨度的轻量 JSONC CST ─────────────

#[derive(Debug, Clone)]
struct Token {
    kind: TokenKind,
    span: Range<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum TokenKind {
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Colon,
    Comma,
    String(String),
    Literal,
}

fn tokenize(text: &str) -> std::result::Result<Vec<Token>, String> {
    let bytes = text.as_bytes();
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        i = skip_trivia(bytes, i)?;
        if i >= bytes.len() {
            break;
        }
        let b = bytes[i];
        match b {
            b'{' => {
                tokens.push(Token {
                    kind: TokenKind::LBrace,
                    span: i..i + 1,
                });
                i += 1;
            }
            b'}' => {
                tokens.push(Token {
                    kind: TokenKind::RBrace,
                    span: i..i + 1,
                });
                i += 1;
            }
            b'[' => {
                tokens.push(Token {
                    kind: TokenKind::LBracket,
                    span: i..i + 1,
                });
                i += 1;
            }
            b']' => {
                tokens.push(Token {
                    kind: TokenKind::RBracket,
                    span: i..i + 1,
                });
                i += 1;
            }
            b':' => {
                tokens.push(Token {
                    kind: TokenKind::Colon,
                    span: i..i + 1,
                });
                i += 1;
            }
            b',' => {
                tokens.push(Token {
                    kind: TokenKind::Comma,
                    span: i..i + 1,
                });
                i += 1;
            }
            b'"' => {
                let start = i;
                let end = scan_json_string(text, start)?;
                let raw = &text[start..end];
                let decoded: String =
                    serde_json::from_str(raw).map_err(|e| format!("JSONC 字符串解析失败: {e}"))?;
                tokens.push(Token {
                    kind: TokenKind::String(decoded),
                    span: start..end,
                });
                i = end;
            }
            _ => {
                let start = i;
                while i < bytes.len()
                    && !bytes[i].is_ascii_whitespace()
                    && !matches!(bytes[i], b'{' | b'}' | b'[' | b']' | b':' | b',' | b'"')
                    && !(bytes[i] == b'/'
                        && i + 1 < bytes.len()
                        && matches!(bytes[i + 1], b'/' | b'*'))
                {
                    i += 1;
                }
                if i == start {
                    return Err(format!("JSONC 词法错误（偏移 {start}）"));
                }
                tokens.push(Token {
                    kind: TokenKind::Literal,
                    span: start..i,
                });
            }
        }
    }
    Ok(tokens)
}

#[derive(Debug)]
struct Node {
    span: Range<usize>,
    value: Value,
    kind: NodeKind,
}

#[derive(Debug)]
enum NodeKind {
    Object { members: Vec<Member> },
    Array { elements: Vec<ArrayElem> },
    Scalar,
}

#[derive(Debug)]
struct Member {
    key: String,
    key_span: Range<usize>,
    value: Node,
    trailing_comma: Option<usize>,
}

#[derive(Debug)]
struct ArrayElem {
    node: Node,
    trailing_comma: Option<usize>,
}

struct Parser<'a> {
    src: &'a str,
    tokens: &'a [Token],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<&'a Token> {
        self.tokens.get(self.pos)
    }

    fn next(&mut self) -> std::result::Result<&'a Token, String> {
        let tok = self
            .tokens
            .get(self.pos)
            .ok_or_else(|| "JSONC 意外结束".to_owned())?;
        self.pos += 1;
        Ok(tok)
    }

    fn parse_value(&mut self) -> std::result::Result<Node, String> {
        let tok = self.peek().ok_or_else(|| "JSONC 缺少值".to_owned())?;
        match &tok.kind {
            TokenKind::LBrace => self.parse_object(),
            TokenKind::LBracket => self.parse_array(),
            TokenKind::String(s) => {
                let span = tok.span.clone();
                let val = Value::String(s.clone());
                self.pos += 1;
                Ok(Node {
                    span,
                    value: val,
                    kind: NodeKind::Scalar,
                })
            }
            TokenKind::Literal => {
                let span = tok.span.clone();
                let raw = &self.src[span.clone()];
                let val: Value =
                    serde_json::from_str(raw).map_err(|e| format!("JSONC 字面量错误: {e}"))?;
                self.pos += 1;
                Ok(Node {
                    span,
                    value: val,
                    kind: NodeKind::Scalar,
                })
            }
            _ => Err(format!("JSONC 意外记号（偏移 {}）", tok.span.start)),
        }
    }

    fn parse_object(&mut self) -> std::result::Result<Node, String> {
        let open = self.next()?;
        let start = open.span.start;
        let mut members = Vec::new();
        let mut map = Map::new();

        loop {
            let next = self.peek().ok_or_else(|| "JSONC 对象未闭合".to_owned())?;
            if next.kind == TokenKind::RBrace {
                let end = next.span.end;
                self.pos += 1;
                return Ok(Node {
                    span: start..end,
                    value: Value::Object(map),
                    kind: NodeKind::Object { members },
                });
            }
            let key_tok = self.next()?;
            let TokenKind::String(key) = &key_tok.kind else {
                return Err(format!(
                    "JSONC 对象键应为字符串（偏移 {}）",
                    key_tok.span.start
                ));
            };
            let key_span = key_tok.span.clone();
            let colon = self.next()?;
            if colon.kind != TokenKind::Colon {
                return Err(format!("JSONC 缺少冒号（偏移 {}）", colon.span.start));
            }
            let value_node = self.parse_value()?;
            let mut trailing_comma = None;
            if let Some(comma) = self.peek()
                && comma.kind == TokenKind::Comma
            {
                trailing_comma = Some(comma.span.start);
                self.pos += 1;
            }
            if map.contains_key(key) {
                return Err(format!(
                    "JSONC 对象包含重复键「{key}」，已拒绝覆写以防静默折叠"
                ));
            }
            map.insert(key.clone(), value_node.value.clone());
            members.push(Member {
                key: key.clone(),
                key_span,
                value: value_node,
                trailing_comma,
            });
            // 若既无逗号又没到 `}`，报语法错。
            if trailing_comma.is_none()
                && !matches!(self.peek().map(|t| &t.kind), Some(TokenKind::RBrace))
            {
                return Err("JSONC 对象成员之间缺少逗号".to_owned());
            }
        }
    }

    fn parse_array(&mut self) -> std::result::Result<Node, String> {
        let open = self.next()?;
        let start = open.span.start;
        let mut elements = Vec::new();
        let mut items = Vec::new();

        loop {
            let next = self.peek().ok_or_else(|| "JSONC 数组未闭合".to_owned())?;
            if next.kind == TokenKind::RBracket {
                let end = next.span.end;
                self.pos += 1;
                return Ok(Node {
                    span: start..end,
                    value: Value::Array(items),
                    kind: NodeKind::Array { elements },
                });
            }
            let elem_node = self.parse_value()?;
            let mut trailing_comma = None;
            if let Some(comma) = self.peek()
                && comma.kind == TokenKind::Comma
            {
                trailing_comma = Some(comma.span.start);
                self.pos += 1;
            }
            items.push(elem_node.value.clone());
            elements.push(ArrayElem {
                node: elem_node,
                trailing_comma,
            });
            if trailing_comma.is_none()
                && !matches!(self.peek().map(|t| &t.kind), Some(TokenKind::RBracket))
            {
                return Err("JSONC 数组元素之间缺少逗号".to_owned());
            }
        }
    }
}

// ───────────── 跨度差分与原位修补 ─────────────

#[derive(Debug, Clone)]
struct TextEdit {
    range: Range<usize>,
    replacement: String,
}

fn diff_node(
    src: &str,
    node: &Node,
    updated: &Value,
    edits: &mut Vec<TextEdit>,
) -> std::result::Result<(), String> {
    if node.value == *updated {
        return Ok(());
    }
    match (&node.kind, updated) {
        (NodeKind::Object { members }, Value::Object(new_map)) => {
            diff_object(src, node, members, new_map, edits)
        }
        (NodeKind::Array { elements }, Value::Array(new_items))
            if has_comments(&src[node.span.clone()])
                && elements.iter().all(|e| e.node.value.is_string())
                && new_items.iter().all(Value::is_string) =>
        {
            diff_string_array(src, node, elements, new_items, edits)
        }
        _ => {
            // B14：非字符串数组或整段替换的值内部含注释时拒绝有损重写，防止静默丢弃用户注释。
            if has_comments(&src[node.span.clone()]) {
                return Err(
                    "目标配置块内部包含无法无损保留的注释，已拒绝覆盖以防破坏注释".to_owned(),
                );
            }
            let indent = line_indent(src, node.span.start);
            let formatted = format_indented(updated, &indent)?;
            edits.push(TextEdit {
                range: node.span.clone(),
                replacement: formatted,
            });
            Ok(())
        }
    }
}

fn diff_object(
    src: &str,
    node: &Node,
    members: &[Member],
    new_map: &Map<String, Value>,
    edits: &mut Vec<TextEdit>,
) -> std::result::Result<(), String> {
    let close_brace = node.span.end - 1;
    let obj_indent = line_indent(src, node.span.start);
    let member_indent = members
        .first()
        .map(|m| line_indent(src, m.key_span.start))
        .unwrap_or_else(|| format!("{obj_indent}  "));

    let mut kept_indices: Vec<usize> = Vec::new();
    for (idx, m) in members.iter().enumerate() {
        if let Some(new_val) = new_map.get(&m.key) {
            kept_indices.push(idx);
            diff_node(src, &m.value, new_val, edits)?;
        } else {
            // 删除被移除的成员。
            let del_range = member_delete_range(src, m);
            edits.push(TextEdit {
                range: del_range,
                replacement: String::new(),
            });
        }
    }

    let added: Vec<(&String, &Value)> = new_map
        .iter()
        .filter(|(k, _)| !members.iter().any(|m| m.key == **k))
        .collect();

    if added.is_empty() {
        // 如果最后一个保留成员后面还有逗号且原本后面还有被删除的成员，去掉多出来的逗号以保持干净。
        if let Some(&last_kept) = kept_indices.last()
            && last_kept + 1 < members.len()
            && let Some(comma_pos) = members[last_kept].trailing_comma
        {
            edits.push(TextEdit {
                range: comma_pos..comma_pos + 1,
                replacement: String::new(),
            });
        }
        return Ok(());
    }

    // 有新增键：确保最后一个保留成员后有逗号。
    if let Some(&last_kept) = kept_indices.last()
        && members[last_kept].trailing_comma.is_none()
    {
        let end = members[last_kept].value.span.end;
        edits.push(TextEdit {
            range: end..end,
            replacement: ",".to_owned(),
        });
    }

    let mut rendered_entries = Vec::with_capacity(added.len());
    for (k, v) in &added {
        let key_json = serde_json::to_string(k).map_err(|e| e.to_string())?;
        let val_json = format_indented(v, &member_indent)?;
        rendered_entries.push(format!("{member_indent}{key_json}: {val_json}"));
    }
    let block = rendered_entries.join(",\n");

    // 决定在 `}` 之前的插入位置。
    let (insert_at, prefix, suffix) =
        insertion_before_close(src, node.span.start, close_brace, &obj_indent);
    edits.push(TextEdit {
        range: insert_at..insert_at,
        replacement: format!("{prefix}{block}{suffix}"),
    });
    Ok(())
}

/// 专门针对含注释的字符串数组（如 `.agents/skills.json` 的 `exclude`）保注释增删。
fn diff_string_array(
    src: &str,
    node: &Node,
    elements: &[ArrayElem],
    new_items: &[Value],
    edits: &mut Vec<TextEdit>,
) -> std::result::Result<(), String> {
    let close_bracket = node.span.end - 1;
    let arr_indent = line_indent(src, node.span.start);
    let elem_indent = elements
        .first()
        .map(|e| line_indent(src, e.node.span.start))
        .unwrap_or_else(|| format!("{arr_indent}  "));

    let new_strs: Vec<&str> = new_items.iter().filter_map(Value::as_str).collect();
    let mut kept_indices: Vec<usize> = Vec::new();
    let mut remaining_counts: std::collections::HashMap<&str, usize> =
        std::collections::HashMap::new();
    for s in &new_strs {
        *remaining_counts.entry(*s).or_insert(0) += 1;
    }

    for (idx, elem) in elements.iter().enumerate() {
        let s = elem.node.value.as_str().unwrap_or_default();
        if let Some(cnt) = remaining_counts.get_mut(s)
            && *cnt > 0
        {
            *cnt -= 1;
            kept_indices.push(idx);
        } else {
            let del_range = span_delete_range(
                src,
                elem.node.span.start,
                elem.node.span.end,
                elem.trailing_comma,
            );
            edits.push(TextEdit {
                range: del_range,
                replacement: String::new(),
            });
        }
    }

    // 计算新增的元素（按 `new_items` 顺序）。
    let mut kept_counts: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    for &idx in &kept_indices {
        if let Some(s) = elements[idx].node.value.as_str() {
            *kept_counts.entry(s).or_insert(0) += 1;
        }
    }
    let mut added: Vec<&str> = Vec::new();
    for s in &new_strs {
        if let Some(cnt) = kept_counts.get_mut(*s)
            && *cnt > 0
        {
            *cnt -= 1;
            continue;
        }
        added.push(*s);
    }

    if added.is_empty() {
        if let Some(&last_kept) = kept_indices.last()
            && last_kept + 1 < elements.len()
            && let Some(comma_pos) = elements[last_kept].trailing_comma
        {
            edits.push(TextEdit {
                range: comma_pos..comma_pos + 1,
                replacement: String::new(),
            });
        }
        return Ok(());
    }

    if let Some(&last_kept) = kept_indices.last()
        && elements[last_kept].trailing_comma.is_none()
    {
        let end = elements[last_kept].node.span.end;
        edits.push(TextEdit {
            range: end..end,
            replacement: ",".to_owned(),
        });
    }

    let mut rendered = Vec::with_capacity(added.len());
    for s in &added {
        let json = serde_json::to_string(s).map_err(|e| e.to_string())?;
        rendered.push(format!("{elem_indent}{json}"));
    }
    let block = rendered.join(",\n");
    let (insert_at, prefix, suffix) =
        insertion_before_close(src, node.span.start, close_bracket, &arr_indent);
    edits.push(TextEdit {
        range: insert_at..insert_at,
        replacement: format!("{prefix}{block}{suffix}"),
    });
    Ok(())
}

fn member_delete_range(src: &str, m: &Member) -> Range<usize> {
    span_delete_range(src, m.key_span.start, m.value.span.end, m.trailing_comma)
}

/// 删除单个成员/元素的字节范围：尽量吃掉本行前导缩进与紧跟的逗号/换行，绝不吞掉其他行的注释。
fn span_delete_range(
    src: &str,
    start: usize,
    value_end: usize,
    trailing_comma: Option<usize>,
) -> Range<usize> {
    let bytes = src.as_bytes();
    let mut del_start = start;
    // 往前扫本行水平空白；如果整行前面只有缩进，连缩进一起删。
    let mut line_start = start;
    while line_start > 0 && matches!(bytes[line_start - 1], b' ' | b'\t') {
        line_start -= 1;
    }
    let own_line_prefix = line_start == 0 || bytes[line_start - 1] == b'\n';
    if own_line_prefix {
        del_start = line_start;
    }

    let mut del_end = trailing_comma.map_or(value_end, |c| c + 1);
    // 往后扫水平空白；如果紧接着换行（没有行尾注释），连换行一起删。
    let mut after = del_end;
    while after < bytes.len() && matches!(bytes[after], b' ' | b'\t' | b'\r') {
        after += 1;
    }
    if own_line_prefix && after < bytes.len() && bytes[after] == b'\n' {
        del_end = after + 1;
    } else if !own_line_prefix && del_start > 0 && bytes[del_start - 1] == b' ' {
        del_start -= 1;
    }
    del_start..del_end
}

/// 计算在 `}` / `]` 前插入多行块的位置和前后换行。
fn insertion_before_close(
    src: &str,
    open_pos: usize,
    close_pos: usize,
    close_indent: &str,
) -> (usize, String, String) {
    let bytes = src.as_bytes();
    let mut line_start = close_pos;
    while line_start > open_pos && matches!(bytes[line_start - 1], b' ' | b'\t') {
        line_start -= 1;
    }
    let close_on_own_line = line_start > open_pos && bytes[line_start - 1] == b'\n';
    if close_on_own_line {
        (line_start, String::new(), "\n".to_owned())
    } else {
        (close_pos, "\n".to_owned(), format!("\n{close_indent}"))
    }
}

fn line_indent(src: &str, offset: usize) -> String {
    let bytes = src.as_bytes();
    let mut line_start = offset;
    while line_start > 0 && bytes[line_start - 1] != b'\n' {
        line_start -= 1;
    }
    let mut end = line_start;
    while end < bytes.len() && matches!(bytes[end], b' ' | b'\t') {
        end += 1;
    }
    src[line_start..end].to_owned()
}

fn format_indented(value: &Value, indent: &str) -> std::result::Result<String, String> {
    let pretty = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    if indent.is_empty() || !pretty.contains('\n') {
        return Ok(pretty);
    }
    let mut out = String::with_capacity(pretty.len() + indent.len() * 4);
    for (idx, line) in pretty.lines().enumerate() {
        if idx > 0 {
            out.push('\n');
            out.push_str(indent);
        }
        out.push_str(line);
    }
    Ok(out)
}

fn apply_edits(src: &str, mut edits: Vec<TextEdit>) -> std::result::Result<String, String> {
    // 按起始偏移降序、终止偏移降序排序，保证从后往前替换不破坏前面的偏移。
    edits.sort_by(|a, b| {
        b.range
            .start
            .cmp(&a.range.start)
            .then_with(|| b.range.end.cmp(&a.range.end))
    });
    // 检查非重叠（允许零长度插入紧贴在前一个替换的末尾）。
    for pair in edits.windows(2) {
        let later = &pair[0];
        let earlier = &pair[1];
        if earlier.range.end > later.range.start {
            return Err("JSONC 跨度修补出现重叠，已拒绝覆盖".to_owned());
        }
    }
    let mut out = src.to_owned();
    for edit in edits {
        out.replace_range(edit.range, &edit.replacement);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_comments_trailing_commas_and_preserves_urls_in_strings() {
        let raw = r#"{
  // 全局 MCP 配置
  "mcpServers": {
    /* 远程地址含双斜杠不能被误剥离 */
    "remote": {
      "serverUrl": "https://api.example.com/mcp/", // 行尾注释
      "disabled": false,
    },
  },
}"#;
        assert!(has_comments(raw));
        assert!(has_comments_or_trailing_commas(raw));
        let val = parse_value(raw).expect("JSONC 应能解析");
        assert_eq!(
            val.pointer("/mcpServers/remote/serverUrl")
                .and_then(Value::as_str),
            Some("https://api.example.com/mcp/")
        );
    }

    #[test]
    fn preserves_comments_on_upsert_modify_and_remove() {
        let original = r#"{
  // 顶层注释：请勿删除
  "mcpServers": {
    // 保留的手写说明
    "keep-me": {
      "command": "node",
      "args": ["keep.js"],
    },
    /* 将被移除的旧服务注释 */
    "old-srv": {
      "command": "old",
    },
  },
}
"#;
        let mut val = parse_value(original).unwrap();
        let servers = val["mcpServers"].as_object_mut().unwrap();
        servers.remove("old-srv");
        servers.insert(
            "new-srv".to_owned(),
            serde_json::json!({ "command": "npx", "args": ["-y", "demo"] }),
        );

        let rendered = render_preserving_comments(original, &val).expect("保注释更新应成功");
        assert!(rendered.contains("// 顶层注释：请勿删除"), "{rendered}");
        assert!(rendered.contains("// 保留的手写说明"), "{rendered}");
        assert!(rendered.contains("\"keep-me\""), "{rendered}");
        assert!(rendered.contains("\"new-srv\""), "{rendered}");
        assert!(!rendered.contains("\"old-srv\""), "{rendered}");
        assert_eq!(parse_value(&rendered).unwrap(), val);
    }

    #[test]
    fn preserves_comments_in_exclude_string_list() {
        let original = r#"{
  // 团队屏蔽的全局技能
  "exclude": [
    // 不在本仓库使用
    "lark-doc",
    "lark-im",
  ],
}
"#;
        let mut val = parse_value(original).unwrap();
        val["exclude"] = serde_json::json!(["lark-doc", "playwright"]);

        let rendered = render_preserving_comments(original, &val).expect("保注释数组更新应成功");
        assert!(rendered.contains("// 团队屏蔽的全局技能"), "{rendered}");
        assert!(rendered.contains("// 不在本仓库使用"), "{rendered}");
        assert!(rendered.contains("\"playwright\""), "{rendered}");
        assert!(!rendered.contains("\"lark-im\""), "{rendered}");
        assert_eq!(parse_value(&rendered).unwrap(), val);
    }

    #[test]
    fn rejects_unclosed_block_comment() {
        assert!(parse_value("{ /* oops }").is_err());
    }

    #[test]
    fn preserves_inline_comments_when_appending_or_removing_last_key() {
        let original = "{\n  \"a\": 1 // keep inline a\n}\n";
        let updated = serde_json::json!({"a": 1, "b": 2});
        let added = render_preserving_comments(original, &updated).expect("追加键应保行尾注释");
        assert!(added.contains("// keep inline a"), "{added}");
        assert_eq!(parse_value(&added).unwrap(), updated);

        let removed = render_preserving_comments(&added, &serde_json::json!({"a": 1}))
            .expect("删除末键应保行尾注释");
        assert!(removed.contains("// keep inline a"), "{removed}");
        assert_eq!(parse_value(&removed).unwrap(), serde_json::json!({"a": 1}));
    }

    #[test]
    fn handles_comment_only_object_insertion() {
        let original = "{\n  // empty config\n}\n";
        let updated = serde_json::json!({"exclude": ["lark-doc"]});
        let rendered = render_preserving_comments(original, &updated).expect("空对象插入应成功");
        assert!(rendered.contains("// empty config"), "{rendered}");
        assert_eq!(parse_value(&rendered).unwrap(), updated);
    }

    #[test]
    fn b13_truncated_escapes_and_multibyte_utf8_never_panic() {
        let truncated_inputs = [
            "{\"a\": \"hello\\",
            "{\"a\": \"hello",
            "{\"a\": \"\\中\"",
            "{\"a\": \"\\中",
            "{\"a\": 1} /*",
            "{\"a\": 1} /",
            "\"",
            "\"\\",
        ];
        for raw in truncated_inputs {
            let _ = has_comments(raw);
            let _ = has_comments_or_trailing_commas(raw);
            assert!(
                parse_value(raw).is_err(),
                "截断输入应返回 Err 而非 panic：{raw:?}"
            );
            assert!(
                render_preserving_comments(raw, &serde_json::json!({})).is_err(),
                "截断输入编辑应返回 Err：{raw:?}"
            );
        }
        // 合法的多字节 UTF-8 注释与字符串正常解析并保注释编辑。
        let utf8 = "{\n  // 中文注释：保留\n  \"标题\": \"你好，世界\"\n}\n";
        let mut val = parse_value(utf8).expect("UTF-8 JSONC 应能解析");
        val["新增"] = serde_json::json!("测试");
        let rendered = render_preserving_comments(utf8, &val).expect("UTF-8 保注释编辑应成功");
        assert!(rendered.contains("// 中文注释：保留"), "{rendered}");
        assert_eq!(parse_value(&rendered).unwrap(), val);
    }

    #[test]
    fn b14_rejects_duplicate_keys_and_lossy_non_string_array_comment_edits() {
        // 无注释重复键也必须被拒绝（防止静默折叠）。
        let dup_plain = "{\"a\": 1, \"a\": 2}\n";
        assert!(
            render_preserving_comments(dup_plain, &serde_json::json!({"a": 2, "b": 3})).is_err()
        );
        // 嵌套重复键（含注释）必须被拒绝。
        let dup_nested = "{\n  // c\n  \"mcpServers\": { \"x\": {}, \"x\": {} }\n}\n";
        assert!(
            render_preserving_comments(dup_nested, &serde_json::json!({"mcpServers": {}})).is_err()
        );

        // 非字符串数组内含注释：若该数组被修改，必须返回 Err 拒绝丢失注释。
        let arr_with_comment = "{\n  \"rules\": [\n    // 重要规则说明\n    { \"name\": \"a\" }\n  ],\n  \"keep\": 1\n}\n";
        let modified_arr = serde_json::json!({
            "rules": [{ "name": "b" }],
            "keep": 1
        });
        assert!(
            render_preserving_comments(arr_with_comment, &modified_arr).is_err(),
            "修改含注释的非字符串数组必须拒写以防丢失注释"
        );

        // 但如果该非字符串数组本身未改动、只改兄弟字段，应无损保留注释并成功。
        let modified_sibling = serde_json::json!({
            "rules": [{ "name": "a" }],
            "keep": 2
        });
        let ok = render_preserving_comments(arr_with_comment, &modified_sibling)
            .expect("未改动的含注释非字符串数组应保留");
        assert!(ok.contains("// 重要规则说明"), "{ok}");
        assert_eq!(parse_value(&ok).unwrap(), modified_sibling);
    }
}
