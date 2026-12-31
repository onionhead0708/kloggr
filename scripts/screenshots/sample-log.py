#!/usr/bin/env python3
"""Writes the sample log used by scripts/screenshots.sh: an order service's
application log with levels, threads, request ids and a few stack traces.
Deterministic (fixed seed), so the screenshots can be taken again."""
import random
import sys
from datetime import datetime, timedelta

random.seed(2026)
out = open(sys.argv[1], "w", encoding="utf-8") if len(sys.argv) > 1 else sys.stdout
lines = int(sys.argv[2]) if len(sys.argv) > 2 else 20000

t = datetime(2026, 12, 30, 8, 0, 0)
loggers = [
    "OrderService",
    "PaymentClient",
    "StockService",
    "RequestLogger",
    "SessionCache",
]
ok = [
    ("INFO", "RequestLogger", "GET /api/orders/{o} 200 {ms} ms"),
    ("INFO", "RequestLogger", "POST /api/orders 201 {ms} ms"),
    ("INFO", "OrderService", "Order {o} created for customer {c} ({n} items)"),
    ("DEBUG", "StockService", "Reserved {n} units of SKU-{s} for order {o}"),
    ("DEBUG", "SessionCache", "Session {sid} refreshed, ttl=1800s"),
    ("INFO", "PaymentClient", "Payment authorized for order {o}: {amt} EUR"),
]
warn = [
    ("WARN", "PaymentClient", "Payment gateway slow: {ms} ms for order {o}, retrying"),
    ("WARN", "StockService", "Low stock for SKU-{s}: {n} left"),
]
err = [
    ("ERROR", "PaymentClient", "Payment failed for order {o}: timeout after 30000 ms"),
    ("ERROR", "OrderService", "Could not create order for customer {c}: connection refused"),
]
trace = [
    "java.net.SocketTimeoutException: Read timed out",
    "\tat java.base/sun.nio.ch.NioSocketImpl.timedRead(NioSocketImpl.java:288)",
    "\tat com.example.orders.PaymentClient.authorize(PaymentClient.java:142)",
    "\tat com.example.orders.OrderService.checkout(OrderService.java:87)",
    "\tat com.example.http.OrderController.create(OrderController.java:55)",
]

i = 0
while i < lines:
    t += timedelta(milliseconds=random.randint(3, 400))
    r = random.random()
    level, logger, msg = random.choice(err if r < 0.006 else warn if r < 0.02 else ok)
    if i == 120:  # an early timeout with a stack trace, for the main screenshot
        level, logger, msg = err[0]
    msg = msg.format(
        o=random.randint(40000, 49999),
        c=random.randint(1000, 9999),
        n=random.randint(1, 9),
        s=random.randint(100, 999),
        ms=random.randint(5, 2500) if level != "INFO" else random.randint(5, 180),
        sid="%08x" % random.getrandbits(32),
        amt="%d.%02d" % (random.randint(5, 400), random.randint(0, 99)),
    )
    thread = "exec-%d" % random.randint(1, 12)
    req = "req-%06x" % random.getrandbits(24)
    out.write(f"{t:%Y-%m-%d %H:%M:%S}.{t.microsecond // 1000:03d} {level:<5} [{thread}] {req} {logger} - {msg}\n")
    i += 1
    if level == "ERROR" and "timeout" in msg:
        for line in trace:
            out.write(line + "\n")
            i += 1
