use crate::parser::ParsedFile;
use forge_core::message::{ReviewFinding, Severity};
use tree_sitter::Node;

pub fn analyze(parsed: &ParsedFile) -> Vec<ReviewFinding> {
    let mut findings = Vec::new();
    let root = parsed.tree.root_node();

    check_deep_nesting(&root, 0, &mut findings, &parsed.source);
    check_long_functions(&root, &mut findings, &parsed.source);

    match parsed.language {
        crate::parser::Language::Rust => {
            check_unwrap_calls(&root, &mut findings, &parsed.source);
        }
        _ => {}
    }

    findings
}

fn check_deep_nesting(node: &Node, depth: usize, findings: &mut Vec<ReviewFinding>, _source: &str) {
    if depth > 5 {
        findings.push(ReviewFinding {
            severity: Severity::Warning,
            category: "complexity".to_string(),
            message: format!("Deep nesting detected (depth {})", depth),
            line: Some(node.start_position().row + 1),
            suggestion: Some("Consider extracting into a separate function".to_string()),
        });
        return; // Don't recurse further for this branch
    }

    let nesting_kinds = ["if_expression", "for_expression", "while_expression",
                         "match_expression", "if_statement", "for_statement",
                         "while_statement", "match_statement", "block"];

    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        let next_depth = if nesting_kinds.contains(&child.kind()) {
            depth + 1
        } else {
            depth
        };
        check_deep_nesting(&child, next_depth, findings, _source);
    }
}

fn check_long_functions(node: &Node, findings: &mut Vec<ReviewFinding>, _source: &str) {
    let fn_kinds = ["function_item", "function_definition", "function_declaration",
                    "method_definition"];

    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        if fn_kinds.contains(&child.kind()) {
            let start = child.start_position().row;
            let end = child.end_position().row;
            let lines = end - start;
            if lines > 50 {
                findings.push(ReviewFinding {
                    severity: Severity::Warning,
                    category: "complexity".to_string(),
                    message: format!("Long function ({} lines)", lines),
                    line: Some(start + 1),
                    suggestion: Some("Consider breaking into smaller functions".to_string()),
                });
            }
        }
        check_long_functions(&child, findings, _source);
    }
}

fn check_unwrap_calls(node: &Node, findings: &mut Vec<ReviewFinding>, source: &str) {
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        if child.kind() == "call_expression" {
            let text = &source[child.byte_range()];
            if text.ends_with(".unwrap()") || text.contains(".unwrap()") {
                findings.push(ReviewFinding {
                    severity: Severity::Warning,
                    category: "error_handling".to_string(),
                    message: "Use of .unwrap() — consider using ? or .expect()".to_string(),
                    line: Some(child.start_position().row + 1),
                    suggestion: Some("Replace with ? operator or .expect(\"reason\")".to_string()),
                });
            }
        }
        check_unwrap_calls(&child, findings, source);
    }
}
