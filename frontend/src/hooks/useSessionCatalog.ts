import { useEffect, useMemo, useRef, useState } from 'react'

import { ManagementConflict, type CatalogClient } from '../api/client'
import type { AnalysisSnapshot, OtlpStatus } from '../model/catalog'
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
  const [otlpStatus, setOtlpStatus] = useState<OtlpStatus | null>(null)
  const [otlpPending, setOtlpPending] = useState(false)
  const [otlpError, setOtlpError] = useState<string | null>(null)
  const [analysis, setAnalysis] = useState<AnalysisSnapshot | null>(null)
  const [analysisLoading, setAnalysisLoading] = useState(false)
  const [analysisError, setAnalysisError] = useState<string | null>(null)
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

  useEffect(() => {
    let disposed = false
    let timer: ReturnType<typeof setTimeout> | null = null
    const poll = async () => {
      try {
        const next = await client.getOtlp()
        if (!disposed) {
          setOtlpStatus(next)
          setOtlpError(null)
        }
      } catch {
        if (!disposed) setOtlpError('OTLP 状态读取失败。')
      }
      if (!disposed) timer = setTimeout(() => void poll(), 1000)
    }
    void poll()
    return () => {
      disposed = true
      if (timer !== null) clearTimeout(timer)
    }
  }, [client])

  const snapshot = conflictSnapshot ?? state.snapshot
  const clearAvailable =
    snapshot !== null && isTerminalScanState(snapshot.scan)
  const selectedSession =
    snapshot?.sessions.find(({ recordId }) => recordId === selectedRecordId) ??
    null
  const catalogRevision = state.snapshot?.revision ?? null

  useEffect(() => {
    if (selectedRecordId === null) {
      setAnalysis(null)
      setAnalysisError(null)
      return
    }
    const controller = new AbortController()
    setAnalysis(null)
    setAnalysisLoading(true)
    setAnalysisError(null)
    void client
      .getAnalysis(selectedRecordId, controller.signal)
      .then((next) => {
        if (!controller.signal.aborted) setAnalysis(next)
      })
      .catch(() => {
        if (!controller.signal.aborted) {
          setAnalysis(null)
          setAnalysisError('分析读取失败。')
        }
      })
      .finally(() => {
        if (!controller.signal.aborted) setAnalysisLoading(false)
      })
    return () => controller.abort()
  }, [client, selectedRecordId, catalogRevision])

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

  const setOtlpEnabled = async (enabled: boolean) => {
    if (otlpPending) return false
    setOtlpPending(true)
    setOtlpError(null)
    try {
      setOtlpStatus(await client.setOtlp(enabled))
      return true
    } catch {
      setOtlpError('OTLP 设置失败，请重试。')
      return false
    } finally {
      setOtlpPending(false)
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
    otlpStatus,
    otlpPending,
    otlpError,
    analysis,
    analysisLoading,
    analysisError,
    setClearConfirmation,
    deleteRecord,
    clearAll,
    restoreRecord,
    setOtlpEnabled,
    dismissDeleteError: () => setDeleteError(null),
    dismissClear: () => {
      setClearConfirmation('')
      setClearError(null)
      setConflictSnapshot(null)
    },
  }
}
