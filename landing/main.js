(() => {
  // Accessible tab groups (showcase + install OS selector)
  const tabButtons = document.querySelectorAll('[role="tab"][data-tab-group]');
  tabButtons.forEach((btn) => {
    btn.addEventListener("click", () => {
      const group = btn.getAttribute("data-tab-group");
      const groupButtons = document.querySelectorAll(
        `[role="tab"][data-tab-group="${group}"]`
      );
      groupButtons.forEach((other) => {
        const isSelected = other === btn;
        other.setAttribute("aria-selected", String(isSelected));
        const panelId = other.getAttribute("aria-controls");
        const panel = panelId ? document.getElementById(panelId) : null;
        if (panel) {
          panel.hidden = !isSelected;
        }
      });
    });
  });

  // One-click clipboard copy for install commands
  const copyButtons = document.querySelectorAll("[data-copy]");
  copyButtons.forEach((btn) => {
    let resetTimer = null;
    const defaultLabel = btn.textContent || "Copy";
    btn.addEventListener("click", async () => {
      const text = btn.getAttribute("data-copy") || "";
      try {
        await navigator.clipboard.writeText(text);
        btn.textContent = "Copied";
        btn.setAttribute("data-copied", "true");
        if (resetTimer) window.clearTimeout(resetTimer);
        resetTimer = window.setTimeout(() => {
          btn.textContent = defaultLabel;
          btn.removeAttribute("data-copied");
        }, 1600);
      } catch {
        // Fallback: select text if clipboard API unavailable
        btn.textContent = "Select & copy";
      }
    });
  });
})();
