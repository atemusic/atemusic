(function () {
  var cfg = JSON.parse(document.getElementById("cfg").textContent);
  var T = cfg.texts;
  var msg = document.getElementById("msg");
  var err = document.getElementById("err");
  var btn = document.getElementById("signin");
  msg.textContent = T.connecting;
  btn.textContent = T.button;
  var LOAD_TIMEOUT_MS = 15000;      // carga de MusicKit JS
  var AUTH_TIMEOUT_MS = 120000;     // authorize(): el usuario debe iniciar sesión en Apple
  var finished = false;
  var delivering = false;

  // Trazas de diagnóstico: nunca incluyen tokens.
  function trace() {
    var a = ["[atemusic-login]"].concat([].slice.call(arguments));
    console.info.apply(console, a);
  }

  function fail(e) {
    if (finished) { return; }
    finished = true;
    btn.hidden = true;
    msg.textContent = T.failed;
    err.textContent = String((e && e.message) || e) + " " + T.pasteHint;
  }
  function withTimeout(p, ms, what) {
    return new Promise(function (resolve, reject) {
      var t = setTimeout(function () { reject(new Error(T.timeout + ": " + what + ".")); }, ms);
      p.then(function (v) { clearTimeout(t); resolve(v); },
             function (e) { clearTimeout(t); reject(e); });
    });
  }
  async function deliver(token) {
    if (finished || delivering) { return; }
    delivering = true;
    if (!token) { throw new Error(T.noToken); }
    trace("enviando token a /callback (longitud " + String(token).length + ")");
    var r = await fetch("/callback", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ nonce: cfg.nonce, token: token })
    });
    trace("callback respondió " + r.status);
    if (!r.ok) { throw new Error("callback " + r.status); }
    finished = true;
    btn.hidden = true;
    msg.textContent = T.done;
    err.textContent = "";
  }

  async function configure() {
    trace("antes de configure; origen " + location.origin);
    await withTimeout(
      Promise.resolve(MusicKit.configure({ developerToken: cfg.developerToken, app: { name: "atemusic", build: "0.1" } })),
      AUTH_TIMEOUT_MS, "MusicKit configure");
    trace("después de configure");
    var music = MusicKit.getInstance();
    // Respaldo: si authorize() no se resuelve pero MusicKit sí cambia de estado, se usa el token.
    music.addEventListener("authorizationStatusDidChange", function (ev) {
      trace("authorizationStatusDidChange", JSON.stringify(ev), "isAuthorized=" + music.isAuthorized);
      if (music.isAuthorized && music.musicUserToken) {
        deliver(music.musicUserToken).catch(fail);
      }
    });
    return music;
  }

  // authorize() se llama dentro de un gesto del usuario (clic): así el popup conserva su opener.
  async function authorize(music) {
    btn.disabled = true;
    msg.textContent = T.connecting;
    trace("antes de authorize");
    try {
      var token = await withTimeout(Promise.resolve(music.authorize()), AUTH_TIMEOUT_MS,
        "authorize");
      trace("authorize resuelto");
      await deliver(token);
    } catch (e) {
      trace("authorize falló: " + String((e && e.message) || e) + "; isAuthorized=" + music.isAuthorized);
      throw e;
    }
  }

  async function run() {
    var music = await configure();
    msg.textContent = "";
    btn.hidden = false;
    btn.addEventListener("click", function () { authorize(music).catch(fail); });
  }
  function start() { run().catch(fail); }
  if (window.MusicKit) {
    start();
  } else {
    var loadTimer = setTimeout(function () {
      fail(new Error("MusicKit JS: js-cdn.music.apple.com"));
    }, LOAD_TIMEOUT_MS);
    document.addEventListener("musickitloaded", function () {
      clearTimeout(loadTimer);
      trace("musickitloaded");
      start();
    });
  }
})();
