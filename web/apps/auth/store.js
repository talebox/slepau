import { fetchE, fetchJson } from "@utils/network";

export const actions = {
	get_sites: (filter) => fetchE("/auth/sites", { query: filter }),
	new_site: () => fetchE("/auth/sites", { method: "POST" }),
	mod_site: (site_id, site) => fetchJson(`/auth/sites/${site_id}`, { method: "PUT", body: site }),
	del_site: (site_id) => fetchE(`/auth/sites/${site_id}`, { method: "DELETE" }),

	get_users: (site_id, filter) => fetchE(`/auth/sites/${site_id}/users`, { query: filter }),
	revoke_user: (site_id, user_id) => fetchE(`/auth/sites/${site_id}/users/${user_id}/revoke`, { method: "POST" }),
	new_user: (site_id, user) => fetchJson(`/auth/sites/${site_id}/users`, { method: "POST", body: user }),
	mod_user: (site_id, user_id, user) => fetchJson(`/auth/sites/${site_id}/users/${user_id}`, { method: "PATCH", body: user }),
	del_user: (site_id, user_id) => fetchE(`/auth/sites/${site_id}/users/${user_id}`, { method: "DELETE" }),

	get_invites: (site_id) => fetchE(`/auth/sites/${site_id}/invites`),
	new_invite: (site_id, invite) => fetchJson(`/auth/sites/${site_id}/invites`, { method: "POST", body: invite }),
	del_invite: (site_id, id) => fetchE(`/auth/sites/${site_id}/invites/${id}`, { method: "DELETE" }),

	new_service: (site_id, service) => fetchJson(`/auth/sites/${site_id}/services`, { method: "POST", body: service }),

	get_admins: (filter) => fetchE(`/auth/admins`, { query: filter }),
	revoke_admin: (user_id) => fetchE(`/auth/admins/${user_id}/revoke`, { method: "POST" }),
	new_admin: (admin) => fetchJson(`/auth/admins`, { method: "POST", body: admin }),
	mod_admin: (user_id, admin) => fetchJson(`/auth/admins/${user_id}`, { method: "PUT", body: admin }),
	del_admin: (user_id) => fetchE(`/auth/admins/${user_id}`, { method: "DELETE" }),
}