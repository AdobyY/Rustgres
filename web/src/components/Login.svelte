<script lang="ts">
  import { api, errorText } from "../lib/api";
  import { enter } from "../lib/app.svelte";
  import Brand from "./Brand.svelte";

  let password = $state("");
  let error = $state("");
  let busy = $state(false);
  let field: HTMLInputElement;

  $effect(() => field.focus());

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    busy = true;
    error = "";
    try {
      await api("POST", "/login", { password });
      await enter();
    } catch (e) {
      error = errorText(e);
      field.select();
    } finally {
      busy = false;
    }
  }
</script>

<main>
  <form onsubmit={submit}>
    <header>
      <Brand size={52} />
      <h1>Rustgres</h1>
      <p class="muted">A calmer place for PostgreSQL.</p>
    </header>
    <div>
      <label for="password">Password</label>
      <input
        id="password"
        type="password"
        autocomplete="current-password"
        required
        bind:value={password}
        bind:this={field}
        aria-invalid={!!error}
        aria-describedby="login-error"
      />
      <p id="login-error" class="error" role="alert">{error}</p>
    </div>
    <button class="primary" disabled={busy}>Log in</button>
  </form>
</main>

<style>
  main { height: 100%; display: grid; place-items: center; padding: 16px; }
  form { display: grid; gap: 16px; width: 100%; max-width: 340px; padding: 32px; border: 1px solid var(--border); border-radius: 16px; background: var(--popover); box-shadow: var(--shadow); }
  header { display: grid; justify-items: center; text-align: center; }
  header h1 { margin-top: 12px; }
  label { display: block; margin-bottom: 4px; font-weight: 500; }
  button { min-height: 34px; }
  .error { min-height: 21px; margin-top: 4px; }
</style>
