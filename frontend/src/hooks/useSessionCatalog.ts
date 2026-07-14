import { useEffect, useMemo, useState } from 'react'

import type { CatalogClient } from '../api/client'
import {
  CatalogPollController,
  type CatalogPollState,
} from './catalogPolling'

export function useSessionCatalog(client: CatalogClient) {
  const controller = useMemo(
    () => new CatalogPollController((signal) => client.getCatalog(signal)),
    [client],
  )
  const [state, setState] = useState<CatalogPollState>(() =>
    controller.getState(),
  )

  useEffect(() => {
    const unsubscribe = controller.subscribe(setState)
    controller.start()
    return () => {
      unsubscribe()
      controller.stop()
    }
  }, [controller])

  return {
    ...state,
    refresh: () => controller.refresh(),
  }
}
