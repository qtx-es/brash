// brash.qtx.es: copy buttons, the install tabs and the theme preview.
"use strict";

function copied(button) {
  button.classList.add("done");
  const was = button.textContent;
  button.textContent = "Copied";
  setTimeout(() => { button.classList.remove("done"); button.textContent = was; }, 1400);
}

document.querySelectorAll(".copy").forEach((button) => {
  button.addEventListener("click", () => {
    const line = button.closest("[data-copy]");
    const target = button.dataset.target && document.getElementById(button.dataset.target);
    const text = line ? line.dataset.copy : target ? target.textContent : "";
    if (navigator.clipboard) {
      navigator.clipboard.writeText(text.trim()).then(() => copied(button), () => {});
    }
  });
});

// a set of tabs: one button chosen; `show` does what the chosen one means
function tabs(selector, show) {
  const buttons = document.querySelectorAll(selector + " button");
  buttons.forEach((button) => {
    button.addEventListener("click", () => {
      buttons.forEach((b) => b.setAttribute("aria-selected", String(b === button)));
      show(button);
    });
  });
}

tabs(".tabs", (button) => {
  document.querySelectorAll(".tab-panel").forEach((panel) => { panel.hidden = panel.id !== button.dataset.tab; });
});

const themeImg = document.getElementById("theme-img");
tabs(".themes", (button) => {
  if (!themeImg || themeImg.getAttribute("src") === button.dataset.theme) return;
  themeImg.classList.add("fading");
  const next = new Image();
  next.onload = () => {
    themeImg.src = button.dataset.theme;
    themeImg.alt = "brash with the " + button.textContent + " theme";
    themeImg.classList.remove("fading");
  };
  next.src = button.dataset.theme;
});
