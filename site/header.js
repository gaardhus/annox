{
  // Resolve links from the script, including on nested spec and 404 pages.
  const script = document.currentScript;
  const root = new URL(".", script.src);
  const header = document.createElement("header");
  header.className = "top wrap";
  const nav = document.createElement("nav");

  const acp = "gemini-cli-cursor-and-other-acp-agents";
  const sections = [
    ["Antigravity CLI", "antigravity-cli", "antigravity-acp"],
    ["Claude Code", "claude-code", "claude-acp"],
    ["Codex", "codex", "codex-acp"],
    ["Copilot CLI", "copilot-cli", "github-copilot-cli"],
    ["Cursor", acp, "cursor"],
    ["Gemini CLI", acp, "gemini"],
    ["OpenCode", "opencode", "opencode-v2"],
    ["pi", "pi", "pi-acp"],
    ["Other agents", "other-agents"],
  ];

  function dropdown(label, links) {
    const group = document.createElement("details");
    group.name = "navigation";
    const trigger = document.createElement("summary");
    trigger.textContent = label;
    const panel = document.createElement("div");
    nav.append(group);
    group.append(trigger, panel);
    panel.append(...links);

    group.addEventListener("keydown", (event) => {
      if (event.key === "Escape" && group.open) {
        group.open = false;
        trigger.focus();
      }
    });
    function dismiss(event) {
      if (!group.contains(event.target) || event.target.closest("a")) {
        group.open = false;
      }
    }
    document.addEventListener("click", dismiss);
    document.addEventListener("focusin", (event) => {
      if (!group.contains(event.target)) group.open = false;
    });
  }

  function link(label, path, icon, size = 18) {
    const anchor = document.createElement("a");
    anchor.href = new URL(path, root);
    anchor.textContent = label;
    if (icon) {
      const image = new Image(size, size);
      image.alt = "";
      image.src = new URL(icon, root);
      anchor.prepend(image);
    }
    const current = path === "spec/"
      ? location.pathname.startsWith(anchor.pathname)
      : !anchor.hash && location.pathname === anchor.pathname;
    if (current) anchor.setAttribute("aria-current", "page");
    return anchor;
  }

  const brand = link("annox", "./", "assets/annox.svg", 32);
  brand.className = "brand";
  header.append(brand, nav);
  nav.append(
    link("How it works", "how-it-works.html"),
    link("Releases", "releases.html"),
    link("Spec", "spec/"),
  );
  dropdown("Editors", [
    link("Neovim", "neovim.html", "editor-icons/neovim.svg"),
    link("VS Code", "vscode.html", "editor-icons/vscode.svg"),
    link("Zed", "zed.html", "editor-icons/zed.svg"),
  ]);
  dropdown("Agents", [
    link("All agents", "agents.html"),
    ...sections.map(([label, id, icon]) =>
      link(label, `agents.html#${id}`, icon && `agent-icons/${icon}.svg`),
    ),
  ]);
  const github = link("GitHub", "https://github.com/gaardhus/annox");
  github.target = "_blank";
  github.rel = "noopener";
  github.setAttribute("aria-label", "GitHub (opens in a new tab)");
  nav.append(github);

  script.replaceWith(header);
}
