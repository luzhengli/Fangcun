//! 资产名写错时的说法：路径写法、查无此名、相近的名字（C-15、C-17）。

use fangcun_core::{Error, Result};

/// 这些命令要的是资产名。给了路径就说清该写什么。
pub fn reject_path(input: &str, example: &str) -> Result<()> {
    let input = input.trim();
    let path = input.starts_with(['~', '.'])
        || input.contains(['/', '\\'])
        || input
            .get(..5)
            .is_some_and(|p| p.eq_ignore_ascii_case("file:"));
    if path {
        return Err(Error::Blocked(format!(
            "{input} 是路径。这里要写资产名，例如 {example}"
        )));
    }
    Ok(())
}

/// 「没有找到：<what>」，有相近的名字就列出来。
pub fn unknown<'a>(
    what: String,
    input: &str,
    candidates: impl IntoIterator<Item = &'a String>,
) -> Error {
    let near = near(input, candidates);
    Error::NotFound(if near.is_empty() {
        what
    } else {
        format!("{what}。相近的名字：{}", near.join("、"))
    })
}

/// 最多三个：改几个字母就能对上的，或互相包含的。越像越靠前。
fn near<'a>(input: &str, candidates: impl IntoIterator<Item = &'a String>) -> Vec<String> {
    let wanted = input.to_lowercase();
    let limit = (wanted.chars().count() / 3).max(2);
    let mut found: Vec<(usize, &String)> = candidates
        .into_iter()
        .filter_map(|name| {
            let other = name.to_lowercase();
            let distance = distance(&wanted, &other);
            let contains =
                wanted.len() >= 3 && (other.contains(&wanted) || wanted.contains(&other));
            (distance <= limit || contains).then_some((distance, name))
        })
        .collect();
    found.sort();
    found.dedup_by(|a, b| a.1 == b.1);
    found.into_iter().take(3).map(|(_, n)| n.clone()).collect()
}

/// 编辑距离（插入、删除、替换各算一步）。
fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let next = (diagonal + usize::from(x != *y))
                .min(row[j] + 1)
                .min(row[j + 1] + 1);
            diagonal = row[j + 1];
            row[j + 1] = next;
        }
    }
    row[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn near_names_are_close_or_contain_each_other() {
        let names: Vec<String> = ["gamma", "harness", "project-harness", "tdd"]
            .map(str::to_owned)
            .to_vec();
        assert_eq!(near("gama", &names), ["gamma"]);
        assert_eq!(near("harnes", &names), ["harness", "project-harness"]);
        assert!(near("lark-doc", &names).is_empty());
    }
}
