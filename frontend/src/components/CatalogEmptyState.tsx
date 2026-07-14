import type { EmptyCatalogScanState } from '../model/catalogPresentation'
import { catalogEmptyStatePresentation } from '../model/catalogPresentation'

type CatalogEmptyStateProps = {
  scan: EmptyCatalogScanState
}

export function CatalogEmptyState({ scan }: CatalogEmptyStateProps) {
  const presentation = catalogEmptyStatePresentation(scan)

  return (
    <section className="catalog-empty-state" aria-labelledby="empty-title">
      <h3 id="empty-title">{presentation.heading}</h3>
      <p>{presentation.description}</p>
      <strong>{presentation.action}</strong>
    </section>
  )
}
