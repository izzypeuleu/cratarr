// An entity's open (SCENARIOS-DC3 REL.8, RLB.4; SCENARIOS-LOOKUPS LK.D3, LK.D6; SCENARIOS-CRED CRED.11): the page sends it when it
// shows the entity, for every account but a key that only reads, whose open the server would refuse ("This key only reads."). The
// page decides no right: a reading key is offered no action that changes anything (CN1's H1), so the entity's own `actions` say it.
// Pure.

/** Whether the viewer the entity was answered for may send its open: it is offered an action that changes something (a POST, a PUT
 *  or a DELETE). A reading key's entity offers only reads. */
export const sendsOpen = (actions: readonly { method: string }[]): boolean => actions.some((a) => a.method !== 'GET');

/** Whether the page sends an entity's open now (REL.8: one per opening): one of Cratarr's own by its id (`id`; none by name), its
 *  entity answered (`actions`), the viewer offered a change (`sendsOpen`), and not opened yet this opening (`opened`, the id the
 *  last open was sent for, or answered as). */
export const openDue = (opened: string | null, id: string | null, actions: readonly { method: string }[] | null): boolean =>
  !!id && !!actions && opened !== id && sendsOpen(actions);
