// harness stub for `common/stores/user` — the real one fetches `/auth/user` at
// module load and fills `user_claims` from the answer. Here the claims are
// fixed at load: the note's view names `john` as its owner, and the harness's
// writer is `john` (edit_preview.test.js does the same through
// `globalThis.__edit_claims.user`).
export let user_claims = (globalThis.__edit_claims ??= { user: "john" })
export let user_promise = Promise.resolve({ user: "john", admin: false, super: false })
export const user_assert_logged_in = () => user_promise
export const user_assert_admin = () => user_promise
export const user_assert_super = () => user_promise
export default { user_claims, user_promise }
