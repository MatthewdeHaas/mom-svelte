import { fail } from '@sveltejs/kit';
import type { Actions, PageServerLoad } from './$types';
import {
	getRecipesWithMarginsPaginated,
	getInvoiceData,
	getCompanies
} from '$lib/server/queries/_rust-dispatch';
import { callerFromLocals } from '$lib/server/api-client';
import { parsePaginationParams } from '$lib/server/queries/pagination';

export const load: PageServerLoad = async ({ url, locals }) => {
	const caller = callerFromLocals(locals);
	const pagination = parsePaginationParams(url, { perPage: 25 });

	const [marginsResult, companies] = await Promise.all([
		getRecipesWithMarginsPaginated(pagination, caller),
		getCompanies({ includeInactive: false }, caller)
	]);

	return {
		margins: marginsResult.data,
		pagination: {
			page: marginsResult.page,
			perPage: marginsResult.perPage,
			total: marginsResult.total,
			totalPages: marginsResult.totalPages
		},
		companies
	};
};

export const actions: Actions = {
	invoice: async ({ request, locals }) => {
		const caller = callerFromLocals(locals);
		const form = await request.formData();
		const companyIds = form
			.getAll('company_id')
			.filter((v): v is string => typeof v === 'string' && v !== '');
		const from = form.get('from') as string;
		const to = form.get('to') as string;

		if (companyIds.length === 0 || !from || !to) {
			return fail(400, {
				action: 'invoice',
				error: 'Choose at least one company and a date range'
			});
		}

		// One invoice per company, in the order they were picked.
		const results = await Promise.all(companyIds.map((id) => getInvoiceData(id, from, to, caller)));
		const invoices = results.filter((inv) => inv !== null);
		if (invoices.length !== companyIds.length) {
			return fail(404, { action: 'invoice', error: 'Company not found' });
		}

		return { action: 'invoice', success: true, invoices, from, to };
	}
};
