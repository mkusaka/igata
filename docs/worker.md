# Asynchronous guest calls

Generated crates include a standard-library worker that owns one guest and its host on a dedicated thread. A bounded FIFO queue serializes access. Each submission returns a Rust future, so an application can use its existing async executor.

```rust
use igata_guest::{Host, Instance, Trap, Worker};
use std::time::{Duration, Instant};

async fn request<H: Host + Send + 'static>(worker: &Worker<H>) -> Result<Vec<u64>, Trap> {
    let end = Instant::now() + Duration::from_millis(100);
    worker.submit_until("add", &[5], end)?.await
}

fn blocking_example(instance: Instance<()>) -> Result<Instance<()>, Trap> {
    let worker = instance.into_worker(8)?;
    let reply = worker.submit("add", &[5])?;
    let value = reply.wait()?;
    assert_eq!(value.len(), 1);
    worker.join()
}
```

The example assumes a scalar export named `add` with one integer argument. Supply arguments in the same raw-bit format as `Instance::invoke`. Vector ABI calls still require direct `invoke128`. Hosts must be transferable across threads and own any data they need.

## Admission and completion

- Queue capacity ranges from 1 to 65,536 pending requests plus one active call. Choose a small queue for workloads with large argument vectors. A full queue or invalid capacity returns `Trap::ResourceLimitExceeded` without waiting.
- Name and argument-count errors are reported during submission. Calls begin as soon as the worker receives them. Polling observes completion. An executor waker receives a notification when the result becomes available. Use `wait` only from a thread that may block.
- `join` closes admission, drains accepted requests and returns the instance with its guest state, remaining fuel and host effects. Call `join` outside the worker thread. Dropping the worker instead signals the active request and abandons the queue as the thread exits.

## Cancellation and deadlines

Each request gets an independent cancellation token. Call `reply.cancel()` or drop the reply to signal it. The owner’s existing cancellation token remains effective across the queue, snapshots and forks. Cancelling one request does not set that token. An absolute request deadline includes time spent waiting in the queue and cannot extend the instance deadline. After execution the original instance deadline is restored. The fuel budget is shared and never replenished by the worker.

Checks occur when dequeuing, at guest budget checkpoints and before returning successful results. A queued request that expires still occupies its slot until dequeued. Completion may race cancellation. Already performed guest writes and host effects remain in place. Synchronous host imports must cooperate or have their own timeouts. A blocked import can delay all replies and thread shutdown. Worker drop does not wait for it. Applications requiring forcible termination should isolate the guest in a separate process.

`cargo test --test worker` compiles a split guest and exercises backpressure, executor wakeup, queued expiry, request cancellation, worker shutdown, owner cancellation and recovery of the instance after a successful drain.
