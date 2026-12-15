// ReelNotes – vefsíða: tungumál (enska sjálfgefin), stýrikerfi gestsins og nýjasta útgáfan.
(function () {
  "use strict";
  var root = document.documentElement;
  var REPO = "Jonasunn/ReelNotes";

  // ---- tungumál: ?lang=is í slóðinni, svo síðasta val, annars enska
  function setLang(l) {
    if (l !== "is") l = "en";
    root.setAttribute("data-lang", l);
    root.lang = l;
    try { localStorage.setItem("rn-lang", l); } catch (e) {}
    document.querySelectorAll("[data-set-lang]").forEach(function (b) {
      b.setAttribute("aria-pressed", b.getAttribute("data-set-lang") === l ? "true" : "false");
    });
    document.title = l === "is"
      ? "ReelNotes – Athugasemdir við myndbönd, ramma fyrir ramma. Ókeypis fyrir Windows og Mac."
      : "ReelNotes – Video feedback, frame by frame. Free for Windows & Mac.";
    markYours();
  }
  var fromUrl = new URLSearchParams(location.search).get("lang");
  var saved = null;
  try { saved = localStorage.getItem("rn-lang"); } catch (e) {}
  document.querySelectorAll("[data-set-lang]").forEach(function (b) {
    b.addEventListener("click", function () { setLang(b.getAttribute("data-set-lang")); });
  });

  // ---- stýrikerfi: aðalhnappurinn sækir rétta skrá
  var ua = navigator.userAgent || "";
  var os = /Mac|iPhone|iPad/.test(ua) ? "mac" : /Windows/.test(ua) ? "windows" : null;
  var files = { windows: "ReelNotes-Setup.exe", mac: "ReelNotes.dmg" };
  var labels = {
    en: { windows: "Download for Windows", mac: "Download for Mac", yours: "Your computer" },
    is: { windows: "Sækja fyrir Windows", mac: "Sækja fyrir Mac", yours: "Þín tölva" }
  };
  function markYours() {
    var l = root.getAttribute("data-lang") === "is" ? "is" : "en";
    if (!os) return;
    var hero = document.getElementById("hero-download");
    if (hero) {
      hero.href = "https://github.com/" + REPO + "/releases/latest/download/" + files[os];
      hero.querySelectorAll(".os-label").forEach(function (s) {
        s.textContent = labels[s.getAttribute("lang")][os];
      });
    }
    document.querySelectorAll(".platform").forEach(function (p) {
      var mine = p.getAttribute("data-os") === os;
      p.classList.toggle("recommended", mine);
      var n = p.querySelector(".n");
      if (n) n.setAttribute("data-yours", labels[l].yours);
    });
  }
  setLang(fromUrl || saved || "en");

  // ---- nýjasta útgáfan og stærð skránna frá GitHub (ef það næst ekki stendur bara ekkert)
  fetch("https://api.github.com/repos/" + REPO + "/releases/latest", { headers: { Accept: "application/vnd.github+json" } })
    .then(function (r) { return r.ok ? r.json() : null; })
    .then(function (rel) {
      if (!rel || !rel.tag_name) return;
      document.querySelectorAll("[data-version]").forEach(function (e) { e.textContent = "· " + rel.tag_name; });
      (rel.assets || []).forEach(function (a) {
        document.querySelectorAll('[data-size="' + a.name + '"]').forEach(function (e) {
          e.textContent = (a.size / 1e6).toFixed(0) + " MB";
        });
      });
    })
    .catch(function () {});
})();
