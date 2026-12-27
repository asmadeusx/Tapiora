<script>
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';
	import { api } from '$lib/api.js';
	import { t } from '$lib/i18n.svelte.js';

	/** @type {'loading' | 'needs_setup' | 'ready' | 'done' | 'error'} */
	let phase = $state('loading');
	let errorMessage = $state('');

	let step = $state(1);
	let adminEmail = $state('');
	let adminPassword = $state('');
	let adminConfirm = $state('');
	let adminName = $state('');
	let orgName = $state('');
	let invFormat = $state('with_org_code');
	let invLength = $state(6);
	let emailEnabled = $state(false);
	let smtpHost = $state('');
	let smtpPort = $state(587);
	let smtpUser = $state('');
	let smtpPass = $state('');
	let fromAddress = $state('');
	let fromName = $state('');
	let demoData = $state(true);
	let submitting = $state(false);
	let submitError = $state('');

	const inventoryPreview = $derived.by(() => {
		const length = Math.max(Number(invLength) || 6, 6);
		const digits = '0'.repeat(Math.max(length - 3, 0)) + '123';
		return invFormat === 'with_org_code' ? `#FP${digits}` : `#${digits}`;
	});

	const steps = $derived([
		{ number: 1, title: t('setup_step1_title') },
		{ number: 2, title: t('setup_step2_title') },
		{ number: 3, title: t('setup_step3_title') },
		{ number: 4, title: t('setup_step4_title') },
		{ number: 5, title: t('setup_step5_title') },
		{ number: 6, title: t('setup_step6_title') },
		{ number: 7, title: t('setup_step7_title') }
	]);

	/**
	 * @param {number} value
	 * @param {boolean} [syncHash]
	 */
	function setStep(value, syncHash = true) {
		if (value < 1 || value > 7) return;
		submitError = '';
		step = value;
		if (syncHash && typeof window !== 'undefined') {
			window.history.replaceState(null, '', `#setup-step-${value}`);
		}
	}

	onMount(async () => {
		try {
			const status = await api('/api/setup/status');
			phase = status.needs_setup ? 'needs_setup' : 'ready';
			if (status.needs_setup && typeof window !== 'undefined') {
				const match = /^#setup-step-([1-7])$/.exec(window.location.hash);
				if (match) step = Number(match[1]);
			}
		} catch (err) {
			errorMessage = err instanceof Error ? err.message : String(err);
			phase = 'error';
		}
	});

	function validateStep() {
		submitError = '';
		if (step === 2) {
			if (!adminEmail.trim() || !adminPassword) {
				submitError = t('common_required');
				return false;
			}
			if (adminPassword !== adminConfirm) {
				submitError = t('setup_password_mismatch');
				return false;
			}
		}
		if (step === 3 && !orgName.trim()) {
			submitError = t('common_required');
			return false;
		}
		if (step === 4 && (Number(invLength) < 6 || Number(invLength) > 32)) {
			submitError = t('setup_inventory_length');
			return false;
		}
		if (step === 5 && emailEnabled && (!smtpHost.trim() || !fromAddress.trim())) {
			submitError = t('common_required');
			return false;
		}
		return true;
	}

	function next() {
		if (!validateStep()) return;
		setStep(step + 1);
	}

	function back() {
		setStep(step - 1);
	}

	async function finish() {
		submitError = '';
		submitting = true;
		try {
			await api('/api/setup/init', {
				method: 'POST',
				body: {
					admin: {
						email: adminEmail.trim(),
						password: adminPassword,
						password_confirm: adminConfirm,
						full_name: adminName.trim()
					},
					organization: { name: orgName.trim() },
					inventory: { format: invFormat, number_length: Number(invLength) },
					email: {
						enabled: emailEnabled,
						smtp_host: emailEnabled ? smtpHost.trim() : null,
						smtp_port: Number(smtpPort) || 587,
						smtp_username: smtpUser.trim(),
						smtp_password: smtpPass,
						from_address: emailEnabled ? fromAddress.trim() : null,
						from_name: fromName.trim()
					},
					demo_data: demoData
				}
			});
			phase = 'done';
		} catch (err) {
			submitError = err instanceof Error ? err.message : t('common_error');
		} finally {
			submitting = false;
		}
	}
</script>

<svelte:head>
	<title>{t('setup_title')}</title>
</svelte:head>

<main>
	<div class="card narrow">
		<h1>{t('setup_title')}</h1>

		{#if phase === 'loading'}
			<p class="muted">{t('setup_checking')}</p>
		{:else if phase === 'ready'}
			<p>{t('setup_already')}</p>
			<div class="actions">
				<a class="button" href="/login">{t('setup_go_login')}</a>
			</div>
		{:else if phase === 'error'}
			<div class="alert alert-error">{errorMessage}</div>
		{:else if phase === 'done'}
			<h2>{t('setup_done_title')}</h2>
			<p>{t('setup_done_text')}</p>
			<div class="actions">
				<a class="button" href="/login">{t('setup_go_login')}</a>
			</div>
		{:else}
			<nav class="steps" aria-label={t('setup_title')}>
				{#each steps as item (item.number)}
					<a
						href={`#setup-step-${item.number}`}
						class={step === item.number ? 'step-dot active' : 'step-dot'}
						aria-current={step === item.number ? 'step' : undefined}
						title={item.title}
						onclick={(event) => {
							event.preventDefault();
							setStep(item.number);
						}}
					>
						<span class="step-number">{item.number}</span>
						{#if step === item.number}
							<span class="step-label">{item.title}</span>
						{/if}
					</a>
				{/each}
			</nav>

			{#if submitError}
				<div class="alert alert-error">{submitError}</div>
			{/if}

			{#if step === 1}
				<h2>{t('setup_step1_title')}</h2>
				<p>{t('setup_step1_text')}</p>
				<div class="actions">
					<button type="button" onclick={() => setStep(2)}>{t('setup_step1_start')}</button>
				</div>
			{:else if step === 2}
				<h2>{t('setup_step2_title')}</h2>
				<form onsubmit={(e) => { e.preventDefault(); next(); }}>
					<label>
						{t('common_email')}
						<input type="email" autocomplete="email" bind:value={adminEmail} required />
					</label>
					<label>
						{t('common_full_name')}
						<input type="text" bind:value={adminName} />
					</label>
					<label>
						{t('common_password')}
						<input type="password" autocomplete="new-password" bind:value={adminPassword} required />
					</label>
					<label>
						{t('profile_new_password_confirm')}
						<input type="password" autocomplete="new-password" bind:value={adminConfirm} required />
					</label>
					<p class="muted">{t('profile_password_hint')}</p>
					<div class="actions">
						<button class="button-ghost" type="button" onclick={back}>{t('common_back')}</button>
						<button type="submit">{t('common_next')}</button>
					</div>
				</form>
			{:else if step === 3}
				<h2>{t('setup_step3_title')}</h2>
				<form onsubmit={(e) => { e.preventDefault(); next(); }}>
					<label>
						{t('setup_org_name')}
						<input type="text" bind:value={orgName} required />
					</label>
					<div class="actions">
						<button class="button-ghost" type="button" onclick={back}>{t('common_back')}</button>
						<button type="submit">{t('common_next')}</button>
					</div>
				</form>
			{:else if step === 4}
				<h2>{t('setup_step4_title')}</h2>
				<form onsubmit={(e) => { e.preventDefault(); next(); }}>
					<label>
						{t('setup_inventory_format')}
						<select bind:value={invFormat}>
							<option value="with_org_code">{t('setup_format_with_code')}</option>
							<option value="without_org_code">{t('setup_format_without_code')}</option>
						</select>
					</label>
					<label>
						{t('setup_inventory_length')}
						<input type="number" min="6" max="32" bind:value={invLength} />
					</label>
					<p>{t('setup_preview')}: <code>{inventoryPreview}</code></p>
					<div class="alert alert-info">{t('setup_inventory_warning')}</div>
					<div class="actions">
						<button class="button-ghost" type="button" onclick={back}>{t('common_back')}</button>
						<button type="submit">{t('common_next')}</button>
					</div>
				</form>
			{:else if step === 5}
				<h2>{t('setup_step5_title')}</h2>
				<form onsubmit={(e) => { e.preventDefault(); next(); }}>
					<label class="checkbox-row">
						<input type="checkbox" bind:checked={emailEnabled} />
						{t('setup_email_enable')}
					</label>
					{#if emailEnabled}
						<label>
							{t('setup_smtp_host')}
							<input type="text" bind:value={smtpHost} required />
						</label>
						<label>
							{t('setup_smtp_port')}
							<input type="number" min="1" max="65535" bind:value={smtpPort} />
						</label>
						<label>
							{t('setup_smtp_user')}
							<input type="text" bind:value={smtpUser} />
						</label>
						<label>
							{t('setup_smtp_password')}
							<input type="password" autocomplete="off" bind:value={smtpPass} />
						</label>
						<label>
							{t('setup_from_address')}
							<input type="email" bind:value={fromAddress} required />
						</label>
						<label>
							{t('setup_from_name')}
							<input type="text" bind:value={fromName} />
						</label>
					{:else}
						<p class="muted">{t('setup_email_skip_hint')}</p>
					{/if}
					<div class="actions">
						<button class="button-ghost" type="button" onclick={back}>{t('common_back')}</button>
						<button type="submit">{t('common_next')}</button>
					</div>
				</form>
			{:else if step === 6}
				<h2>{t('setup_step6_title')}</h2>
				<form onsubmit={(e) => { e.preventDefault(); next(); }}>
					<label class="checkbox-row">
						<input type="checkbox" bind:checked={demoData} />
						{t('setup_demo_label')}
					</label>
					<div class="actions">
						<button class="button-ghost" type="button" onclick={back}>{t('common_back')}</button>
						<button type="submit">{t('common_next')}</button>
					</div>
				</form>
			{:else if step === 7}
				<h2>{t('setup_step7_title')}</h2>
				<p>{t('setup_summary_admin')}: <strong>{adminEmail}</strong> ({adminName || '—'})</p>
				<p>{t('setup_summary_org')}: <strong>{orgName}</strong></p>
				<p>{t('setup_summary_inventory')}: <code>{inventoryPreview}</code></p>
				<p>{t('setup_summary_email')}: {emailEnabled ? t('setup_enabled') : t('setup_disabled')}</p>
				<p>{t('setup_summary_demo')}: {demoData ? t('setup_yes') : t('setup_no')}</p>
				<div class="actions">
					<button class="button-ghost" type="button" onclick={back} disabled={submitting}>
						{t('common_back')}
					</button>
					<button type="button" onclick={finish} disabled={submitting}>
						{submitting ? t('setup_submitting') : t('setup_submit')}
					</button>
				</div>
			{/if}
		{/if}
	</div>
</main>
