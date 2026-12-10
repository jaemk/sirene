// Landing page wiring: the tab groups and copy buttons.
(function () {
  // A tab group: buttons with `data-<key>` select the element with the same `data-<target>`.
  // Each group is scoped to its own container, so several groups can share a page.
  function tabs(buttonSel, key, targetSel, target, scopeOf) {
    document.querySelectorAll(buttonSel).forEach(function (button) {
      button.addEventListener("click", function () {
        var scope = scopeOf(button);
        var name = button.dataset[key];
        scope.querySelectorAll(buttonSel).forEach(function (b) {
          var on = b === button;
          b.classList.toggle("is-active", on);
          b.setAttribute("aria-selected", on ? "true" : "false");
        });
        scope.querySelectorAll(targetSel).forEach(function (p) {
          var on = p.dataset[target] === name;
          p.classList.toggle("is-active", on);
          p.hidden = !on;
        });
      });
    });
  }
  // The tab buttons sit in a `.tabs` row; its parent holds the panels.
  tabs(".tab", "tab", ".panel", "panel", function (b) { return b.closest(".tabs").parentNode; });

  document.querySelectorAll("button.copy").forEach(function (button) {
    button.addEventListener("click", function () {
      if (!navigator.clipboard) return;
      navigator.clipboard.writeText(button.dataset.copy).then(function () {
        button.textContent = "Copied";
        setTimeout(function () { button.textContent = "Copy"; }, 1400);
      });
    });
  });
})();
