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
    showError("Enter your owner password.");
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
    let payload = {};
    try {
      payload = await res.json();
    } catch {
      // ignore non-JSON error body
    }
    if (res.status === 429) {
      const wait = typeof payload.retryAfterSec === "number" ? payload.retryAfterSec : 60;
      showError(`Too many attempts. Try again in ${wait}s.`);
    } else {
      showError(payload.error || `Sign in failed (${res.status}).`);
    }
  } catch {
    showError("Network error while signing in.");
  } finally {
    submitButton.disabled = false;
  }
});
