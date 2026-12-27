<script>
	import { goto } from '$app/navigation';
	import { api } from '$lib/api.js';
	import { auth } from '$lib/auth.svelte.js';
	import { t } from '$lib/i18n.svelte.js';
	import { toast } from '$lib/toast.svelte.js';

	/** @typedef {{ id: string, user_id: string, name: string, created_at: string, last_used_at: string | null, revoked_at: string | null }} ApiToken */

	let loading = $state(true);
	let saving = $state(false);
	let started = $state(false);
	let assetsCount = $state(0);
	let tokens = $state(/** @type {ApiToken[]} */ ([]));
	let tokenName = $state('');
	let createdToken = $state('');
	let creatingToken = $state(false);

	let organizationName = $state('');
	let inventoryFormat = $state('with_org_code');
	let inventoryLength = $state(6);

	let emailEnabled = $state(false);
	let smtpHost = $state('');
	let smtpPort = $state(587);
	let smtpUser = $state('');
	let smtpPassword = $state('');
	let smtpPasswordSet = $state(false);
	let fromAddress = $state('');
	let fromName = $state('Tapiora');

	let warrantyDays = $state('30, 60, 90');
	let webhookUrl = $state('');
	let telegramToken = $state('');
	let telegramTokenSet = $state(false);
	let telegramChat = $state('');
	let scheduledEnabled = $state(false);
	let scheduledPeriod = $state('weekly');
	let scheduledRecipients = $state('');

	let oidcEnabled = $state(false);
	let oidcIssuer = $state('');
	let oidcClientId = $state('');
	let oidcSecret = $state('');
	let oidcSecretSet = $state(false);
	let oidcDefaultRole = $state('readonly');
	let ldapEnabled = $state(false);
	let ldapUrl = $state('');
	let ldapBaseDn = $state('');
	let ldapDnTemplate = $state('');
	let ldapDefaultRole = $state('readonly');

	let emailRetention = $state(90);
	let eventsRetention = $state(365);
	let passwordLevel = $state('top1000');
	let passwordMinLength = $state(4);
	let passwordHistoryCount = $state(5);
	let passwordExpiryDays = $state(0);

	$effect(() => {
		if (!auth.loaded) return;
		if (!auth.user) {
			goto('/login', { replaceState: true });
			return;
		}
		if (auth.user.role !== 'admin') {
			goto('/', { replaceState: true });
			return;
		}
		if (!started) {
			started = true;
			void loadAll();
		}
	});

	/** @param {Record<string, any>} data @param {string} key @param {string} fallback */
	function str(data, key, fallback = '') {
		const value = data[key];
		return typeof value === 'string' ? value : fallback;
	}

	/** @param {Record<string, any>} data @param {string} key @param {boolean} fallback */
	function bool(data, key, fallback = false) {
		return typeof data[key] === 'boolean' ? data[key] : fallback;
	}

	/** @param {Record<string, any>} data @param {string} key @param {number} fallback */
	function num(data, key, fallback = 0) {
		return typeof data[key] === 'number' ? data[key] : fallback;
	}

	async function loadAll() {
		loading = true;
		try {
			const [settingsPayload, tokensPayload, assetsPayload] = await Promise.all([
				api('/api/v1/settings'),
				api('/api/v1/tokens'),
				api('/api/v1/assets?page=1&per_page=1')
			]);
			const d = settingsPayload.data ?? {};
			organizationName = str(d, 'organization_name');
			inventoryFormat = str(d, 'inventory_format', 'with_org_code');
			inventoryLength = num(d, 'inventory_number_length', 6);
			emailEnabled = bool(d, 'email_enabled');
			smtpHost = str(d, 'email_smtp_host');
			smtpPort = num(d, 'email_smtp_port', 587);
			smtpUser = str(d, 'email_smtp_username');
			smtpPassword = '';
			smtpPasswordSet = bool(d, 'email_smtp_password_set');
			fromAddress = str(d, 'email_from_address');
			fromName = str(d, 'email_from_name', 'Tapiora');
			const days = Array.isArray(d.warranty_notify_days) ? d.warranty_notify_days : [30, 60, 90];
			warrantyDays = days.join(', ');
			webhookUrl = str(d, 'notify_webhook_url');
			telegramToken = '';
			telegramTokenSet = bool(d, 'notify_telegram_bot_token_set');
			telegramChat = str(d, 'notify_telegram_chat_id');
			scheduledEnabled = bool(d, 'scheduled_report_enabled');
			scheduledPeriod = str(d, 'scheduled_report_period', 'weekly');
			scheduledRecipients = str(d, 'scheduled_report_recipients');
			oidcEnabled = bool(d, 'oidc_enabled');
			oidcIssuer = str(d, 'oidc_issuer');
			oidcClientId = str(d, 'oidc_client_id');
			oidcSecret = '';
			oidcSecretSet = bool(d, 'oidc_client_secret_set');
			oidcDefaultRole = str(d, 'oidc_default_role', 'readonly');
			ldapEnabled = bool(d, 'ldap_enabled');
			ldapUrl = str(d, 'ldap_url');
			ldapBaseDn = str(d, 'ldap_base_dn');
			ldapDnTemplate = str(d, 'ldap_user_dn_template');
			ldapDefaultRole = str(d, 'ldap_default_role', 'readonly');
			emailRetention = num(d, 'email_outbox_retention_days', 90);
			eventsRetention = num(d, 'events_retention_days', 365);
			passwordLevel = str(d, 'password_policy_level', 'top1000');
			passwordMinLength = num(d, 'password_min_length', 4);
			passwordHistoryCount = num(d, 'password_history_count', 5);
			passwordExpiryDays = num(d, 'password_expiry_days', 0);
			tokens = tokensPayload.data ?? [];
			assetsCount = assetsPayload.meta?.total ?? 0;
		} catch (err) {
			toast(err instanceof Error ? err.message : t('common_error'), 'error');
		} finally {
			loading = false;
		}
	}

	/** @param {SubmitEvent} event */
	async function saveSettings(event) {
		event.preventDefault();
		saving = true;
		const days = warrantyDays
			.split(/[,\s;]+/)
			.map((part) => Number(part))
			.filter((value) => Number.isInteger(value) && value > 0);
		/** @type {Record<string, unknown>} */
		const body = {
			organization_name: organizationName.trim(),
			inventory_format: inventoryFormat,
			inventory_number_length: Number(inventoryLength),
			email_enabled: emailEnabled,
			email_smtp_host: smtpHost.trim(),
			email_smtp_port: Number(smtpPort),
			email_smtp_username: smtpUser.trim(),
			email_from_address: fromAddress.trim(),
			email_from_name: fromName.trim(),
			warranty_notify_days: days.length > 0 ? days : [30],
			notify_webhook_url: webhookUrl.trim(),
			notify_telegram_chat_id: telegramChat.trim(),
			scheduled_report_enabled: scheduledEnabled,
			scheduled_report_period: scheduledPeriod,
			scheduled_report_recipients: scheduledRecipients.trim(),
			oidc_enabled: oidcEnabled,
			oidc_issuer: oidcIssuer.trim(),
			oidc_client_id: oidcClientId.trim(),
			oidc_default_role: oidcDefaultRole,
			ldap_enabled: ldapEnabled,
			ldap_url: ldapUrl.trim(),
			ldap_base_dn: ldapBaseDn.trim(),
			ldap_user_dn_template: ldapDnTemplate.trim(),
			ldap_default_role: ldapDefaultRole,
			email_outbox_retention_days: Number(emailRetention),
			events_retention_days: Number(eventsRetention),
			password_policy_level: passwordLevel,
			password_min_length: Number(passwordMinLength),
			password_history_count: Number(passwordHistoryCount),
			password_expiry_days: Number(passwordExpiryDays)
		};
		if (smtpPassword.trim()) body.email_smtp_password = smtpPassword.trim();
		if (telegramToken.trim()) body.notify_telegram_bot_token = telegramToken.trim();
		if (oidcSecret.trim()) body.oidc_client_secret = oidcSecret.trim();
		try {
			const payload = await api('/api/v1/settings', { method: 'PUT', body });
			if (payload.meta?.inventory_format_changed_with_assets) {
				toast(t('settings_inventory_changed'), 'info');
			} else {
				toast(t('settings_saved'));
			}
			smtpPassword = '';
			telegramToken = '';
			oidcSecret = '';
			await loadAll();
		} catch (err) {
			toast(err instanceof Error ? err.message : t('common_error'), 'error');
		} finally {
			saving = false;
		}
	}

	async function createToken() {
		if (!tokenName.trim()) {
			toast(t('common_required'), 'error');
			return;
		}
		creatingToken = true;
		createdToken = '';
		try {
			const payload = await api('/api/v1/tokens', {
				method: 'POST',
				body: { name: tokenName.trim() }
			});
			createdToken = payload.data.token;
			tokenName = '';
			const tokensPayload = await api('/api/v1/tokens');
			tokens = tokensPayload.data;
		} catch (err) {
			toast(err instanceof Error ? err.message : t('common_error'), 'error');
		} finally {
			creatingToken = false;
		}
	}

	/** @param {ApiToken} token */
	async function revokeToken(token) {
		try {
			await api(`/api/v1/tokens/${token.id}/revoke`, { method: 'POST' });
			toast(t('settings_token_revoked'));
			const tokensPayload = await api('/api/v1/tokens');
			tokens = tokensPayload.data;
		} catch (err) {
			toast(err instanceof Error ? err.message : t('common_error'), 'error');
		}
	}
</script>

<svelte:head>
	<title>{t('settings_title')}</title>
</svelte:head>

<main>
	<div class="card">
		<h1>{t('settings_title')}</h1>
		{#if loading}
			<p class="muted">{t('common_loading')}</p>
		{:else}
			<form onsubmit={saveSettings}>
				<section class="settings-section">
					<h2>{t('settings_org')}</h2>
					<div class="form-grid">
						<label>
							{t('settings_org_name')}
							<input type="text" bind:value={organizationName} />
						</label>
						<label>
							{t('settings_inventory_format')}
							<select bind:value={inventoryFormat}>
								<option value="with_org_code">{t('settings_inventory_with_org')}</option>
								<option value="without_org_code">{t('settings_inventory_without_org')}</option>
							</select>
						</label>
						<label>
							{t('settings_inventory_length')}
							<input type="number" min="6" max="32" bind:value={inventoryLength} />
						</label>
					</div>
					{#if assetsCount > 0}
						<p class="muted">{t('settings_inventory_warning')}</p>
					{/if}
				</section>

				<section class="settings-section">
					<h2>{t('settings_email')}</h2>
					<label class="checkbox-row"><input type="checkbox" bind:checked={emailEnabled} /> {t('settings_email_enabled')}</label>
					<div class="form-grid">
						<label>{t('settings_smtp_host')}<input type="text" bind:value={smtpHost} /></label>
						<label>{t('settings_smtp_port')}<input type="number" min="1" max="65535" bind:value={smtpPort} /></label>
						<label>{t('settings_smtp_user')}<input type="text" bind:value={smtpUser} autocomplete="off" /></label>
						<label>
							{t('settings_smtp_password')}
							<input type="password" bind:value={smtpPassword} autocomplete="new-password" placeholder={smtpPasswordSet ? '••••••••' : ''} />
						</label>
						<label>{t('settings_from_address')}<input type="email" bind:value={fromAddress} /></label>
						<label>{t('settings_from_name')}<input type="text" bind:value={fromName} /></label>
					</div>
					<p class="muted">{t('settings_secret_hint')}</p>
				</section>

				<section class="settings-section">
					<h2>{t('settings_notifications')}</h2>
					<label>{t('settings_warranty_days')}<input type="text" bind:value={warrantyDays} /></label>
					<div class="form-grid">
						<label>{t('settings_webhook')}<input type="url" bind:value={webhookUrl} /></label>
						<label>{t('settings_telegram_chat')}<input type="text" bind:value={telegramChat} /></label>
						<label>
							{t('settings_telegram_token')}
							<input type="password" bind:value={telegramToken} autocomplete="off" placeholder={telegramTokenSet ? '••••••••' : ''} />
						</label>
						<label>
							{t('settings_scheduled_period')}
							<select bind:value={scheduledPeriod}>
								<option value="daily">{t('settings_scheduled_daily')}</option>
								<option value="weekly">{t('settings_scheduled_weekly')}</option>
							</select>
						</label>
					</div>
					<label class="checkbox-row"><input type="checkbox" bind:checked={scheduledEnabled} /> {t('settings_scheduled_enabled')}</label>
					<label>{t('settings_scheduled_recipients')}<input type="text" bind:value={scheduledRecipients} placeholder="admin@example.com" /></label>
					<p class="muted">{t('settings_secret_hint')}</p>
				</section>

				<section class="settings-section">
					<h2>{t('settings_sso')}</h2>
					<label class="checkbox-row"><input type="checkbox" bind:checked={oidcEnabled} /> {t('settings_oidc_enabled')}</label>
					<div class="form-grid">
						<label>{t('settings_oidc_issuer')}<input type="url" bind:value={oidcIssuer} placeholder="https://id.example.com" /></label>
						<label>{t('settings_oidc_client_id')}<input type="text" bind:value={oidcClientId} /></label>
						<label>
							{t('settings_oidc_secret')}
							<input type="password" bind:value={oidcSecret} autocomplete="off" placeholder={oidcSecretSet ? '••••••••' : ''} />
						</label>
						<label>
							{t('settings_oidc_default_role')}
							<select bind:value={oidcDefaultRole}>
								<option value="readonly">{t('settings_roles_readonly')}</option>
								<option value="employee">{t('settings_roles_employee')}</option>
							</select>
						</label>
					</div>
					<label class="checkbox-row"><input type="checkbox" bind:checked={ldapEnabled} /> {t('settings_ldap_enabled')}</label>
					<div class="form-grid">
						<label>{t('settings_ldap_url')}<input type="text" bind:value={ldapUrl} placeholder="ldap://dc.example.local:389" /></label>
						<label>{t('settings_ldap_base_dn')}<input type="text" bind:value={ldapBaseDn} placeholder="dc=example,dc=local" /></label>
						<label>{t('settings_ldap_dn_template')}<input type="text" bind:value={ldapDnTemplate} placeholder={'uid={email},ou=users,{base_dn}'} /></label>
						<label>
							{t('settings_ldap_default_role')}
							<select bind:value={ldapDefaultRole}>
								<option value="readonly">{t('settings_roles_readonly')}</option>
								<option value="employee">{t('settings_roles_employee')}</option>
							</select>
						</label>
					</div>
				</section>

				<section class="settings-section">
					<h2>{t('settings_password_policy')}</h2>
					<div class="form-grid">
						<label>
							{t('settings_password_level')}
							<select bind:value={passwordLevel}>
								<option value="top1000">{t('settings_password_top1000')}</option>
								<option value="top10000">{t('settings_password_top10000')}</option>
							</select>
						</label>
						<label>
							{t('settings_password_min_length')}
							<input type="number" min="4" max="128" bind:value={passwordMinLength} />
						</label>
						<label>
							{t('settings_password_history')}
							<input type="number" min="0" max="20" bind:value={passwordHistoryCount} />
						</label>
						<label>
							{t('settings_password_expiry')}
							<input type="number" min="0" max="3650" bind:value={passwordExpiryDays} />
						</label>
					</div>
					<p class="muted">{t('settings_password_hint')}</p>
				</section>

				<section class="settings-section">
					<h2>{t('settings_retention')}</h2>
					<div class="form-grid">
						<label>{t('settings_email_retention')}<input type="number" min="0" max="36500" bind:value={emailRetention} /></label>
						<label>{t('settings_events_retention')}<input type="number" min="0" max="36500" bind:value={eventsRetention} /></label>
					</div>
				</section>

				<div class="actions">
					<button type="submit" disabled={saving}>{t('common_save')}</button>
				</div>
			</form>

			<section class="settings-section">
				<h2>{t('settings_integrations')}</h2>
				<p class="muted">{t('settings_1c_hint')}</p>
				<div class="actions">
					<a class="button button-ghost" href="/api/v1/integrations/1c/assets.csv" download>{t('integrations_1c_export')}</a>
					<a class="button button-ghost" href="/api/v1/import/templates/assets" download>{t('reports_import_template')}</a>
					<a class="button button-ghost" href="/admin/health">{t('nav_health')}</a>
				</div>
			</section>

			<section class="settings-section">
				<h2>{t('settings_tokens')}</h2>
				{#if createdToken}
					<div class="alert alert-info">
						{t('settings_token_created')} <code>{createdToken}</code>
					</div>
				{/if}
				<div class="actions token-create-row">
					<input type="text" bind:value={tokenName} placeholder={t('settings_token_name')} aria-label={t('settings_token_name')} />
					<button type="button" disabled={creatingToken} onclick={createToken}>{t('settings_token_create')}</button>
				</div>
				{#if tokens.length === 0}
					<p class="muted">{t('settings_token_empty')}</p>
				{:else}
					<div class="table-wrap">
						<table>
							<thead>
								<tr>
									<th>{t('settings_token_name')}</th>
									<th>{t('settings_token_created_at')}</th>
									<th>{t('settings_token_last_used')}</th>
									<th>{t('licenses_active')}</th>
									<th>{t('licenses_actions')}</th>
								</tr>
							</thead>
							<tbody>
								{#each tokens as token (token.id)}
									<tr>
										<td>{token.name}</td>
										<td>{new Date(token.created_at).toLocaleString()}</td>
										<td>{token.last_used_at ? new Date(token.last_used_at).toLocaleString() : '—'}</td>
										<td>{token.revoked_at ? '—' : '✓'}</td>
										<td>
											{#if !token.revoked_at}
												<button class="button-ghost" type="button" onclick={() => revokeToken(token)}>{t('settings_token_revoke')}</button>
											{/if}
										</td>
									</tr>
								{/each}
							</tbody>
						</table>
					</div>
				{/if}
			</section>
		{/if}
	</div>
</main>
