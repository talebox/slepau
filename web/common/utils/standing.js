/**
 * **The one ladder**, as a token carries it (`docs/auth_super.md`).
 *
 * Auth mints `role` as one word — `member` · `admin` · `super` — and every
 * screen that asks "may they?" asks it here. A leaf module on purpose: both
 * `@stores/user` (which fetches) and `@stores/registry` (which must not, or
 * every page holding a gear would ask `/auth/user` on a 2/s door) read the
 * same table.
 *
 * A claim that isn't there is a member. That is the whole migration: a token
 * minted before standings had a name carries neither word, and reads as the
 * resting value until its holder signs in again.
 */

/** Ordered, so "at least an admin" is a comparison and not a list. */
const RANK = { member: 0, admin: 1, super: 2 };

/** The word this person's token carries, `member` when it carries none. */
export const standing = (claims) =>
	RANK[claims?.role] === undefined ? "member" : claims.role;

/** Does this standing reach `want` (`"admin"` · `"super"`)? */
export const reaches = (claims, want) => RANK[standing(claims)] >= RANK[want];

/** Runs the people — an admin, or the super above them. */
export const is_admin = (claims) => reaches(claims, "admin");

/** Has the box. */
export const is_super = (claims) => reaches(claims, "super");
