import { Button } from '../../../ui/button'
import { locale } from '../../../core/locale'
import { listInvoices } from '../api'

export function InvoiceList() {
  return <Button label={`${String(listInvoices().length)} ${locale}`} />
}
