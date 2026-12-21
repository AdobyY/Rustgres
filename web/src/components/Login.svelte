<script lang="ts">
  import { api, errorText } from "../lib/api";
  import { enter } from "../lib/app.svelte";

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
    <h1>Rustgres</h1>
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
  form { display: grid; gap: 16px; width: 100%; max-width: 320px; }
  label { display: block; margin-bottom: 4px; }
  .error { min-height: 21px; margin-top: 4px; }
</style>
