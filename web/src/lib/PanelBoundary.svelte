<script lang="ts">
  // Each panel view in its own error boundary (0.18.12, the owner's crate item part 4): a view that throws shows its error in its
  // place, said on this page's log (lib/deviceLog, area `page`), and the panel goes on; the next view, by its key, starts clean.
  // One throw had left every crate opened after it gray on its loading mark.
  import type { Snippet } from 'svelte';
  import { note } from './deviceLog';

  let { key, children }: { key: unknown; children: Snippet } = $props();

  const words = (e: unknown) => (e instanceof Error ? e.message : String(e));
  function logged(e: unknown) {
    console.error(e);
    const fields = { view: String(key ?? ''), error: words(e), stack: e instanceof Error ? (e.stack ?? '').slice(0, 2000) : '' };
    note('warn', 'a panel view failed', fields, 'page');
  }
</script>

{#key key}
  <svelte:boundary onerror={logged}>
    {@render children()}
    {#snippet failed(error)}
      <div class="failed" role="alert">
        <p class="what">This view failed.</p>
        <p class="why">{words(error)}</p>
      </div>
    {/snippet}
  </svelte:boundary>
{/key}

<style>
  .failed {
    display: grid;
    gap: 6px;
    padding: 24px 16px;
  }

  .what {
    margin: 0;
    font-weight: 600;
  }

  .why {
    margin: 0;
    color: var(--muted);
    overflow-wrap: anywhere;
  }
</style>
