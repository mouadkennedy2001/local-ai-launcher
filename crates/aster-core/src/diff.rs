//! Deterministic unified diff generator (no external diff binary required).

const MAX_LCS_CELLS: usize = 200_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OpKind {
    Equal,
    Delete,
    Insert,
}

#[derive(Debug, Clone)]
struct Op {
    kind: OpKind,
    text: String,
}

fn lines_of(text: &str) -> Vec<String> {
    text.lines().map(|s| s.to_string()).collect()
}

/// Produce a unified diff (`--- a/path`, `+++ b/path`, `@@ ... @@`).
pub fn unified_diff(path: &str, old: &str, new: &str, context: usize) -> String {
    let a = lines_of(old);
    let b = lines_of(new);
    let ops = diff_ops(&a, &b);
    let mut out = format!("--- a/{path}\n+++ b/{path}\n");

    let changes: Vec<usize> = ops
        .iter()
        .enumerate()
        .filter(|(_, op)| op.kind != OpKind::Equal)
        .map(|(i, _)| i)
        .collect();
    if changes.is_empty() {
        return out;
    }

    // Expand changed positions into context windows and merge overlaps.
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    for &idx in &changes {
        let start = idx.saturating_sub(context);
        let end = (idx + context + 1).min(ops.len());
        if let Some(last) = ranges.last_mut() {
            if start <= last.1 {
                last.1 = last.1.max(end);
                continue;
            }
        }
        ranges.push((start, end));
    }

    for (start, end) in ranges {
        let mut old_no = 1usize;
        let mut new_no = 1usize;
        for (i, op) in ops.iter().enumerate() {
            if i < start {
                match op.kind {
                    OpKind::Equal | OpKind::Delete => old_no += 1,
                    OpKind::Insert => new_no += 1,
                }
            }
        }
        let mut hunk_old_count = 0usize;
        let mut hunk_new_count = 0usize;
        let mut body = String::new();
        for op in &ops[start..end] {
            match op.kind {
                OpKind::Equal => {
                    body.push(' ');
                    body.push_str(&op.text);
                    body.push('\n');
                    hunk_old_count += 1;
                    hunk_new_count += 1;
                }
                OpKind::Delete => {
                    body.push('-');
                    body.push_str(&op.text);
                    body.push('\n');
                    hunk_old_count += 1;
                }
                OpKind::Insert => {
                    body.push('+');
                    body.push_str(&op.text);
                    body.push('\n');
                    hunk_new_count += 1;
                }
            }
        }
        out.push_str(&format!(
            "@@ -{old_no},{hunk_old_count} +{new_no},{hunk_new_count} @@\n"
        ));
        out.push_str(&body);
    }
    out
}

fn diff_ops(a: &[String], b: &[String]) -> Vec<Op> {
    let n = a.len();
    let m = b.len();
    if n.saturating_mul(m) > MAX_LCS_CELLS {
        // Deterministic fallback for very large files: whole-block replacement.
        let mut ops = Vec::with_capacity(n + m);
        for line in a {
            ops.push(Op {
                kind: OpKind::Delete,
                text: line.clone(),
            });
        }
        for line in b {
            ops.push(Op {
                kind: OpKind::Insert,
                text: line.clone(),
            });
        }
        return ops;
    }

    let mut dp = vec![vec![0u32; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            dp[i][j] = if a[i] == b[j] {
                dp[i + 1][j + 1] + 1
            } else {
                dp[i + 1][j].max(dp[i][j + 1])
            };
        }
    }

    let mut ops = Vec::new();
    let (mut i, mut j) = (0usize, 0usize);
    while i < n || j < m {
        if i < n && j < m && a[i] == b[j] {
            ops.push(Op {
                kind: OpKind::Equal,
                text: a[i].clone(),
            });
            i += 1;
            j += 1;
        } else if j < m && (i == n || dp[i][j + 1] >= dp[i + 1][j]) {
            ops.push(Op {
                kind: OpKind::Insert,
                text: b[j].clone(),
            });
            j += 1;
        } else {
            ops.push(Op {
                kind: OpKind::Delete,
                text: a[i].clone(),
            });
            i += 1;
        }
    }
    ops
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn produces_add_and_delete_lines() {
        let d = unified_diff(
            "file.rs",
            "fn a() {}\nfn b() {}\n",
            "fn a() {}\nfn c() {}\n",
            1,
        );
        assert!(d.contains("-fn b() {}"));
        assert!(d.contains("+fn c() {}"));
        assert!(d.contains("@@ -1,2 +1,2 @@"));
    }

    #[test]
    fn identical_text_yields_no_hunks() {
        assert!(!unified_diff("a.txt", "same\n", "same\n", 2).contains("@@"));
    }
}
