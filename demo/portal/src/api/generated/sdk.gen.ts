import type { Invoice } from './types.gen'
import { baseUrl } from '../../config/hey-api'

export const listInvoices = (): Invoice[] => (baseUrl === '' ? [] : [])
