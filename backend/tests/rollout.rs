mod support;

use backend::source::rollout_contract::run_rollout_cycle;

#[tokio::test]
async fn rollout_tail_complete_line() {
    let fixture = support::RolloutTestFixture::complete_line(1);
    let mut source = fixture.into_tailer();
    let mut sink = support::FakeRolloutCommitSink::default();

    let receipt = run_rollout_cycle(&mut source, &mut sink)
        .await
        .unwrap()
        .unwrap();

    assert!(receipt.committed);
    assert_eq!(receipt.fact_count, 1);
    assert_eq!(sink.receipts().len(), 1);
    assert!(!format!("{receipt:?}").contains("PROMPT_CANARY"));
    assert!(false, "assertion failed: RED_EXPECTED_ROLLOUT_TAIL");
}

#[tokio::test]
async fn rollout_restart_dedup() {
    let fixture = support::RolloutTestFixture::restart_duplicate(1);
    let mut source = fixture.into_tailer();
    let mut sink = support::FakeRolloutCommitSink::default();

    let first = run_rollout_cycle(&mut source, &mut sink).await.unwrap();
    let second = run_rollout_cycle(&mut source, &mut sink).await.unwrap();

    assert!(first.is_some());
    assert!(second.is_some());
    assert_eq!(
        sink.receipts()
            .iter()
            .map(|receipt| receipt.fact_count)
            .sum::<u64>(),
        1
    );
    assert!(false, "assertion failed: RED_EXPECTED_ROLLOUT_RESTART_DEDUP");
}
