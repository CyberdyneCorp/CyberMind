// Runs before the page is drawn, so nothing jumps later: decides whether the 3D map can be shown. Without it the page
// shows one still picture for every form.

(function () {
  function hasWebGL() {
    const context = document.createElement("canvas").getContext("webgl2");
    context?.getExtension("WEBGL_lose_context")?.loseContext();
    return Boolean(context);
  }

  function preload(path) {
    const link = document.createElement("link");
    link.rel = "modulepreload";
    link.href = path;
    document.head.append(link);
  }

  const calm = matchMedia("(prefers-reduced-motion: reduce)").matches;
  const modules = window.HTMLScriptElement?.supports?.("importmap");
  if (calm || !modules || !hasWebGL()) return;
  const { classList } = document.documentElement;
  classList.add("live");
  // main.js handles its own errors, but not that it could not be loaded.
  const undo = (event) => event.target.src?.endsWith("/main.js") && classList.remove("live");
  window.addEventListener("error", undo, { capture: true });
  ["vendor/three/three.core.js", "vendor/three/three.module.js", "landing/scene/scene.js"].forEach((path) => preload(`./${path}`));
})();
