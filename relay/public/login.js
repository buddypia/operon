import { setLanguage, t } from "/i18n.js";

// The relay chose the page's language from the request; the errors follow it.
setLanguage(document.documentElement.lang);

const form = document.getElementById("login-form");
const passwordInput = document.getElementById("login-password");
const submitButton = document.getElementById("login-submit");
const errorBanner = document.getElementById("login-error");

function showError(message) {
  errorBanner.textContent = message;
  errorBanner.classList.remove("hidden");
}

form.addEventListener("submit", async (event) => {
  event.preventDefault();
  errorBanner.classList.add("hidden");
  const password = passwordInput.value;
  if (!password) {
    showError(t("passwordEmpty"));
    return;
  }

  submitButton.disabled = true;
  try {
    const res = await fetch("/api/auth/login", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ password }),
    });
    if (res.ok) {
      // Clear sensitive input and reload so the #pair= fragment (if present) proceeds into the app.
      passwordInput.value = "";
      location.reload();
      return;
    }
    if (res.status === 429) {
      let payload = {};
      try {
        payload = await res.json();
      } catch {
        // ignore non-JSON error body
      }
      const wait = typeof payload.retryAfterSec === "number" ? payload.retryAfterSec : 60;
      showError(t("tooManyAttempts", { n: wait }));
    } else if (res.status === 401) {
      showError(t("wrongPassword"));
    } else {
      showError(t("signInFailed", { status: res.status }));
    }
  } catch {
    showError(t("signInNetwork"));
  } finally {
    submitButton.disabled = false;
  }
});
