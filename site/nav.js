// Enhance the static links so navigation still works without JavaScript.
{
  const nav = document.querySelector(".top nav");
  const agents = nav.querySelector('a[href$="agents.html"]');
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
    links[0].before(group);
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

  function addIcon(link, path) {
    const image = new Image(18, 18);
    image.alt = "";
    image.src = new URL(path, agents.href);
    link.prepend(image);
  }

  const editors = ["neovim", "vscode", "zed"].map((id) => {
    const link = nav.querySelector(`a[href$="${id}.html"]`);
    addIcon(link, `editor-icons/${id}.svg`);
    return link;
  });
  dropdown("Editors", editors);

  agents.textContent = "All agents";
  dropdown("Agents", [
    agents,
    ...sections.map(([label, id, icon]) => {
      const link = document.createElement("a");
      link.href = agents.href + "#" + id;
      link.textContent = label;
      if (icon) addIcon(link, `agent-icons/${icon}.svg`);
      return link;
    }),
  ]);
}
