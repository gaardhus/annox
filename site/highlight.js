// Highlights shell commands on the site's hand-written pages. It uses the classes Pygments
// gives the docs pages (assets/docs/build.py), so style.css colors both the same way:
// comments, strings, variables, options, and operators.
const rules = [
  [/(?<=^|\s)#.*/y, "c1"],
  [/"(?:[^"\\]|\\.)*"/y, "s2"],
  [/'[^']*'/y, "s1"],
  [/\$\w+|\$\{[^}]*\}/y, "nv"],
  [/(?<![\w-])--?[A-Za-z][\w-]*/y, "na"],
  [/\$\(|[|&;()\\]/y, "o"],
];

const escape = (text) =>
  text.replace(/[&<>]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;" })[c]);

export function highlightShell(text) {
  let html = "";
  let plain = "";
  for (let i = 0; i < text.length; ) {
    let matched = false;
    for (const [rule, cls] of rules) {
      rule.lastIndex = i;
      const m = rule.exec(text);
      if (m) {
        html += escape(plain) + `<span class="${cls}">${escape(m[0])}</span>`;
        plain = "";
        i += m[0].length;
        matched = true;
        break;
      }
    }
    if (!matched) plain += text[i++];
  }
  return html + escape(plain);
}

// Code marked as shell in the page. Without JavaScript it stays as written.
for (const code of document.querySelectorAll("code.shell")) {
  code.innerHTML = highlightShell(code.textContent);
}
