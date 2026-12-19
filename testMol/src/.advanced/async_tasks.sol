//! Async and structured concurrency (GRAMMAR 5.22): `async`, `await`, `task` and `spawn`.

pub async fetchUser(id int) Res<str, NetFault> { client.get(f"/users/{id}").await? }

pub async main2() {
    next := timeout(1.sec(), rx.recv()).await.Ok{it}.Err{ println("timeout"); return }
}

useTasks() {
    task {
        a := spawn { fetchUser(1).await }
        b := spawn { fetchUser(2).await }
        first := a.await.Ok{it}.Err{ panic(it) }
        second := b.await.Ok{it}.Err{ panic(it) }
    }
    greeting := task.block { fetchGreeting().await }
    println(greeting)
}
