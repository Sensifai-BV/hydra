document.documentElement.classList.add("js");

const systemDark = matchMedia("(prefers-color-scheme: dark)");
const themeButton = document.querySelector(".theme");
const isDark = () => (document.documentElement.dataset.theme ?? (systemDark.matches ? "dark" : "light")) === "dark";
const showTheme = () => {
  themeButton.classList.toggle("night", isDark());
  themeButton.setAttribute("aria-pressed", isDark());
};
themeButton.addEventListener("click", () => {
  const theme = isDark() ? "light" : "dark";
  document.documentElement.dataset.theme = theme;
  try { localStorage.setItem("theme", theme); } catch {}
  showTheme();
});
systemDark.addEventListener("change", showTheme);
showTheme();

const showStars = (n) => {
  const link = document.querySelector(".github");
  const short = n < 1000 ? `${n}` : `${(n / 1000).toFixed(n < 10000 ? 1 : 0).replace(".0", "")}k`;
  link.querySelector("b").textContent = short;
  link.querySelector(".stars").hidden = false;
  link.setAttribute("aria-label", `GitHub, ${n} stars`);
};
const loadStars = async () => {
  const saved = JSON.parse(sessionStorage.getItem("stars"));
  if (saved && Date.now() - saved.at < 3600e3) return showStars(saved.n);
  const answer = await fetch("https://api.github.com/repos/Sensifai-BV/hydra");
  if (!answer.ok) return;
  const n = (await answer.json()).stargazers_count;
  showStars(n);
  sessionStorage.setItem("stars", JSON.stringify({ n, at: Date.now() }));
};
loadStars().catch(() => {});

for (const pre of document.querySelectorAll("main pre")) {
  if (!navigator.clipboard) break;
  const box = document.createElement("div");
  box.className = "code";
  pre.replaceWith(box);
  const copy = document.createElement("button");
  copy.type = "button";
  copy.textContent = "Copy";
  copy.addEventListener("click", async () => {
    await navigator.clipboard.writeText(pre.textContent.trimEnd());
    copy.textContent = "Copied";
    setTimeout(() => (copy.textContent = "Copy"), 1500);
  });
  box.append(pre, copy);
}

for (const table of document.querySelectorAll("main table")) {
  const box = document.createElement("div");
  box.className = "scroll";
  table.replaceWith(box);
  box.append(table);
}

const windows = /Windows/.test(navigator.userAgent);
for (const tabs of document.querySelectorAll(".tabs")) {
  const panels = [...tabs.children];
  const bar = document.createElement("div");
  bar.className = "bar";
  bar.setAttribute("role", "tablist");
  const show = (chosen) => {
    panels.forEach((p, i) => (p.hidden = i !== chosen));
    [...bar.children].forEach((b, i) => b.setAttribute("aria-selected", i === chosen));
  };
  panels.forEach((panel, i) => {
    const button = document.createElement("button");
    button.type = "button";
    button.setAttribute("role", "tab");
    button.textContent = panel.title;
    panel.removeAttribute("title");
    button.addEventListener("click", () => show(i));
    bar.append(button);
  });
  tabs.prepend(bar);
  const mine = windows ? [...bar.children].findIndex((b) => b.textContent === "PowerShell") : 0;
  show(Math.max(mine, 0));
}

const start = document.getElementById("every-option");
if (start) {
  const groups = [];
  let item = null;
  for (let el = start.nextElementSibling; el; el = el.nextElementSibling) {
    if (el.tagName === "H2") {
      groups.push({ head: [el], items: [] });
      item = null;
    } else if (groups.length) {
      const group = groups[groups.length - 1];
      if (el.matches("h3, h4")) group.items.push((item = []));
      (item || group.head).push(el);
    }
  }
  const box = document.createElement("input");
  box.type = "search";
  box.className = "filter";
  box.placeholder = "Filter options, for example proxy or -C";
  box.setAttribute("aria-label", "Filter options");
  const none = document.createElement("p");
  none.textContent = "No option matches.";
  none.hidden = true;
  groups[0].head[0].before(box, none);
  const text = (els) => els.map((e) => e.textContent).join(" ");
  const all = groups.flatMap((g) => g.items.map((els) => ({ g, els, text: text(els), title: els[0].textContent })));
  const apply = () => {
    const words = box.value.trim().split(/\s+/).filter(Boolean);
    const letter = words.length === 1 && /^-[^-]$/.test(words[0]);
    const hit = (i) =>
      letter
        ? i.title.includes(words[0] + ",")
        : words.every((w) => i.text.toLowerCase().includes(w.toLowerCase()));
    for (const i of all) {
      i.shown = hit(i);
      for (const e of i.els) e.hidden = !i.shown;
    }
    for (const g of groups) {
      const any = all.some((i) => i.g === g && i.shown);
      for (const e of g.head) e.hidden = !any;
    }
    none.hidden = all.some((i) => i.shown);
  };
  box.addEventListener("input", apply);
  window.addEventListener("hashchange", () => {
    const to = document.getElementById(decodeURIComponent(location.hash.slice(1)));
    if (to && !to.offsetParent) {
      box.value = "";
      apply();
      to.scrollIntoView();
    }
  });
}
