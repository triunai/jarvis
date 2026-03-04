-- ============================================
-- SAMPLE DATA — not real holdings
-- For real positions, use supabase/seed.local.sql (gitignored)
-- ============================================

INSERT INTO accounts (id, name, broker, account_type) VALUES
    ('a0000000-0000-0000-0000-000000000001', 'Demo Brokerage', 'Sample Broker', 'brokerage');

INSERT INTO positions (account_id, ticker, shares, avg_cost_basis, acquired_at, notes) VALUES
    ('a0000000-0000-0000-0000-000000000001', 'CVX', 50, 168.00, '2024-06-15', 'Energy exposure — DCA thesis'),
    ('a0000000-0000-0000-0000-000000000001', 'GLD', 10, 5200.00, '2024-03-01', 'Gold hedge against USD debasement');

INSERT INTO watchlist (ticker, thesis, target_price) VALUES
    ('KSA', 'Saudi Arabia ETF — oil revenue diversification play', 42.00),
    ('XOM', 'Peer comparison target vs CVX', 105.00);
