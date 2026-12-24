/* GithubRepo-sync — CAMADA C: transporte HTTP (ApiError + api + reconsulta).
   Script clássico carregado antes de app.js. */

/* ==========================================================================
   CAMADA C — transporte HTTP e casos de uso. ApiError é `class` (escopo lexical)
   de propósito: os testes leem error.name/code/status, não o símbolo global.
   ========================================================================== */
class ApiError extends Error {
  constructor(message, code, status = 0) {
    super(message);
    this.name = "ApiError";
    this.code = code;
    this.status = status;
  }

  /* Indeterminado = não sabemos o que aconteceu no disco. Numa operação
     destrutiva, tratar isso como falha mente para o usuário. */
  get indeterminate() {
    return this.code === "TIMEOUT" || this.code === "NETWORK";
  }
}

async function api(path, options = {}, timeoutMs = 90000) {
  const attempt = async () => {
    const controller = timeoutMs > 0 ? new AbortController() : null;
    const timer = controller ? window.setTimeout(() => controller.abort(), timeoutMs) : null;
    try {
      const request = { ...options };
      if (!request.signal && controller) request.signal = controller.signal;
      const response = await fetch(path, request);
      const payload = await response.json().catch(() => ({}));
      if (!response.ok) {
        const detail = payload && payload.detail;
        throw new ApiError(
          typeof detail === "string" ? detail : `HTTP ${response.status}`,
          "HTTP",
          response.status
        );
      }
      return payload;
    } catch (error) {
      if (error instanceof ApiError) throw error;
      if (error && error.name === "AbortError") throw new ApiError("Tempo esgotado", "TIMEOUT");
      throw new ApiError(`Servidor local não respondeu: ${error.message}`, "NETWORK");
    } finally {
      if (timer) window.clearTimeout(timer);
    }
  };
  try {
    return await attempt();
  } catch (error) {
    // Só é login remoto quando o servidor está em modo remoto e ainda não
    // autenticou. Um 401 do GitHub (token inválido) em modo local não pode
    // abrir o prompt de token remoto.
    const canPrompt =
      error instanceof ApiError && error.status === 401 &&
      typeof window !== "undefined" && typeof window.prompt === "function";
    if (!canPrompt) throw error;
    const auth = await fetch("/api/auth").catch(() => null);
    const authInfo = auth && auth.ok ? await auth.json().catch(() => ({})) : {};
    if (!authInfo || authInfo.remote !== true || authInfo.authenticated === true) throw error;
    const token = window.prompt("Servidor em modo remoto: informe o token de acesso.");
    if (!token) throw error;
    const login = await fetch("/api/auth", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ token }),
    }).catch(() => null);
    if (!login || !login.ok) throw error;
    return attempt();
  }
}

/* Reconsulta o GitHub para descobrir o que de fato aconteceu depois de um
   erro indeterminado. Devolve "desconhecido" quando nem a reconsulta
   responde — aí, e só aí, cabe dizer que não se sabe. */
async function settleByRecheck(name) {
  try {
    const result = await api(`/api/check?path=${encodeURIComponent(state.base)}`, {}, 60000);
    const found = (result.items || []).find((entry) => entry.name === name);
    if (!found) return { known: false };
    if (found.error) return { known: true, done: false, reason: found.error };
    if (found.behind === false) return { known: true, done: true };
    if (found.behind === true) return { known: true, done: false, reason: "o commit remoto ainda não é o local" };
    return { known: false };
  } catch {
    return { known: false };
  }
}

