import { InvoiceList } from '../features/billing/components/invoice-list'
import { currentUser } from '../features/users/api'

export function BillingPage() {
  return <main aria-label={currentUser()}><InvoiceList /></main>
}
