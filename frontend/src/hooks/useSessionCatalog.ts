import { useEffect, useMemo, useRef, useState } from 'react'

import { ManagementConflict, type CatalogClient } from '../api/client'
import {
  CatalogPollController,
  isTerminalScanState,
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
  const [conflictSnapshot, setConflictSnapshot] = useState(
    state.snapshot,
  )
  const [deletePending, setDeletePending] = useState(false)
  const [deleteError, setDeleteError] = useState<string | null>(null)
  const [clearPending, setClearPending] = useState(false)
  const [clearError, setClearError] = useState<string | null>(null)
  const [clearConfirmation, setClearConfirmation] = useState('')
  const [restorePendingId, setRestorePendingId] = useState<string | null>(null)
  const [restoreError, setRestoreError] = useState<string | null>(null)
  const [selectedRecordId, setSelectedRecordId] = useState<string | null>(null)
  const deleteInFlight = useRef(false)
  const clearInFlight = useRef(false)
  const restoreInFlight = useRef(false)

  useEffect(() => {
    const unsubscribe = controller.subscribe(setState)
    controller.start()
    return () => {
      unsubscribe()
      controller.stop()
    }
  }, [controller])

  const snapshot = conflictSnapshot ?? state.snapshot
  const clearAvailable =
    snapshot !== null && isTerminalScanState(snapshot.scan)
  const selectedSession =
    snapshot?.sessions.find(({ recordId }) => recordId === selectedRecordId) ??
    null

  const selectRecord = (recordId: string) => {
    if (snapshot?.sessions.some(({ recordId: current }) => current === recordId)) {
      setSelectedRecordId(recordId)
    }
  }

  const clearSelection = () => setSelectedRecordId(null)

  const refreshCommitted = async () => {
    await controller.refresh()
    setConflictSnapshot(null)
  }

  const deleteRecord = async (recordId: string) => {
    if (deleteInFlight.current) return false
    deleteInFlight.current = true
    setDeletePending(true)
    setDeleteError(null)
    try {
      await client.deleteSession(recordId)
      await refreshCommitted()
      if (selectedRecordId === recordId) clearSelection()
      return true
    } catch {
      setDeleteError('删除失败，请重试。')
      return false
    } finally {
      deleteInFlight.current = false
      setDeletePending(false)
    }
  }

  const clearAll = async () => {
    if (clearInFlight.current) return false
    if (snapshot === null || !clearAvailable) {
      setClearError('扫描完成后才能清空。')
      return false
    }
    if (clearConfirmation !== '清空') return false

    clearInFlight.current = true
    setClearPending(true)
    setClearError(null)
    try {
      await client.clearSessions({
        confirmation: clearConfirmation,
        expectedRevision: snapshot.revision,
        expectedCount: snapshot.sessions.length,
      })
      await refreshCommitted()
      clearSelection()
      setClearConfirmation('')
      return true
    } catch (error) {
      if (error instanceof ManagementConflict) {
        setConflictSnapshot(error.currentSnapshot)
        setClearConfirmation('')
        setClearError('目录已变化，请按新的数量重新确认。')
      } else {
        setClearError('清空失败，请重试。')
      }
      return false
    } finally {
      clearInFlight.current = false
      setClearPending(false)
    }
  }

  const restoreRecord = async (ignoredId: string) => {
    if (restoreInFlight.current) return false
    restoreInFlight.current = true
    setRestorePendingId(ignoredId)
    setRestoreError(null)
    try {
      await client.restoreIgnored(ignoredId)
      await refreshCommitted()
      return true
    } catch {
      setRestoreError('重新导入失败，请重试。')
      return false
    } finally {
      restoreInFlight.current = false
      setRestorePendingId(null)
    }
  }

  return {
    ...state,
    snapshot,
    selectedRecordId,
    selectedSession,
    selectRecord,
    clearSelection,
    deletePending,
    deleteError,
    clearPending,
    clearError,
    clearConfirmation,
    clearAvailable,
    restorePendingId,
    restoreError,
    setClearConfirmation,
    deleteRecord,
    clearAll,
    restoreRecord,
    dismissDeleteError: () => setDeleteError(null),
    dismissClear: () => {
      setClearConfirmation('')
      setClearError(null)
    },
  }
}
