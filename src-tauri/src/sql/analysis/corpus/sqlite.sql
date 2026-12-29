-- Valid SQLite against the test catalog (see `tests.rs`). Not one line here may be marked.

PRAGMA foreign_keys = OFF;
BEGIN TRANSACTION;
SELECT * FROM customers;
SELECT id, name, email FROM customers WHERE country = 'AR' ORDER BY name COLLATE NOCASE;
SELECT c.id, c.name FROM main.customers AS c WHERE c.created_at > datetime('now', '-30 days');
SELECT "id", [name], `email` FROM "customers";
SELECT id FROM customers WHERE name = "Ana";
SELECT "not a column" FROM customers;
SELECT count(*) AS total, country FROM customers GROUP BY country HAVING total > 10 ORDER BY total DESC;
SELECT o.id, o.total, c.name
FROM orders o
JOIN customers c ON c.id = o.customer_id
LEFT JOIN order_items i ON i.order_id = o.id
WHERE o.status IN ('paid', 'shipped') AND i.order_id IS NULL;
SELECT * FROM products JOIN categories USING (name);
SELECT * FROM orders NATURAL JOIN customers;
SELECT * FROM orders o CROSS JOIN customers c;
SELECT name FROM customers c WHERE EXISTS (SELECT 1 FROM orders o WHERE o.customer_id = c.id);
SELECT x.n FROM (SELECT id AS n FROM products) AS x WHERE x.n > 3;
WITH recent AS (SELECT customer_id, sum(total) AS spent FROM orders GROUP BY customer_id)
SELECT c.name, r.spent FROM recent r JOIN customers c ON c.id = r.customer_id ORDER BY r.spent DESC LIMIT 10;
WITH RECURSIVE cnt(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM cnt WHERE x < 10) SELECT x FROM cnt;
SELECT id, total, rank() OVER (PARTITION BY customer_id ORDER BY total DESC) AS place FROM orders;
SELECT id, sum(total) OVER win FROM orders WINDOW win AS (ORDER BY created_at ROWS BETWEEN UNBOUNDED PRECEDING AND CURRENT ROW);
SELECT strftime('%Y', created_at) AS year, count(*) FROM orders GROUP BY year;
SELECT CAST(total AS INTEGER), typeof(total), total || ' units' FROM orders;
SELECT CASE WHEN total > 100 THEN 'big' ELSE 'small' END, iif(total > 10, 1, 0), coalesce(status, 'none') FROM orders;
SELECT id FROM products WHERE name GLOB 'a*' OR name LIKE 'b%' ESCAPE '\' OR name REGEXP 'c';
SELECT rowid, oid, _rowid_ FROM customers;
SELECT * FROM sqlite_master WHERE type = 'table';
SELECT name FROM sqlite_schema;
SELECT * FROM pragma_table_info('customers');
SELECT key, value FROM json_each('{"a":1}');
SELECT j.value FROM orders, json_each(orders.status) AS j;
SELECT * FROM temp.scratch_from_before;
SELECT * FROM attached_db.some_table;
SELECT id FROM customers WHERE id = ? AND name = ?1 AND email = :email AND country = @country AND created_at = $when;
SELECT id FROM customers INDEXED BY customers_email WHERE email = 'x';
SELECT id FROM customers NOT INDEXED;
SELECT id FROM customers UNION SELECT id FROM orders ORDER BY id;
VALUES (1, 'one'), (2, 'two');
SELECT id FROM customers WHERE name IS NOT NULL AND email ISNULL;
SELECT id FROM customers LIMIT 10 OFFSET 5;
SELECT id FROM orders WHERE total BETWEEN 1 AND 10 AND status IS NOT 'void';
SELECT CURRENT_TIMESTAMP, CURRENT_DATE, CURRENT_TIME;
SELECT name AS n FROM customers WHERE n LIKE 'A%';
SELECT x'1F', 'it''s';

INSERT INTO customers (name, email, country) VALUES ('Ana', 'ana@example.com', 'AR');
INSERT OR REPLACE INTO products (id, name, price) VALUES (1, 'Chair', 10);
INSERT OR IGNORE INTO categories (id, name) VALUES (1, 'Furniture');
INSERT INTO customers (id, name) VALUES (1, 'x') ON CONFLICT (id) DO UPDATE SET name = excluded.name;
INSERT INTO orders (customer_id, total) SELECT id, 0 FROM customers WHERE country = 'UY';
INSERT INTO orders DEFAULT VALUES;
INSERT INTO customers (name) VALUES ('Bo') RETURNING id;
REPLACE INTO products (id, name) VALUES (2, 'Table');

UPDATE customers SET name = upper(name) WHERE id = 1;
UPDATE OR IGNORE customers SET email = lower(email);
UPDATE orders SET total = total * 1.1 FROM customers c WHERE c.id = orders.customer_id AND c.country = 'AR';
UPDATE products SET (name, price) = ('x', 1) WHERE id = 3;
DELETE FROM orders WHERE created_at < date('now', '-1 year');
DELETE FROM orders WHERE id IN (SELECT order_id FROM order_items WHERE quantity = 0) RETURNING id;

CREATE TABLE audit_log (id INTEGER PRIMARY KEY, happened_at TEXT DEFAULT CURRENT_TIMESTAMP, payload TEXT);
INSERT INTO audit_log (payload) VALUES ('{}');
SELECT id, happened_at, payload FROM audit_log;
CREATE TEMP TABLE scratch AS SELECT id, name FROM customers;
SELECT name FROM scratch;
ALTER TABLE customers ADD COLUMN nickname TEXT;
SELECT nickname FROM customers;
CREATE VIEW big_orders AS SELECT * FROM orders WHERE total > 1000;
SELECT * FROM big_orders;
CREATE INDEX IF NOT EXISTS customers_email ON customers (email);
CREATE TRIGGER orders_ai AFTER INSERT ON orders
BEGIN
  INSERT INTO audit_log (payload) VALUES (NEW.id);
  UPDATE customers SET name = name WHERE id = NEW.customer_id;
END;
CREATE VIRTUAL TABLE docs USING fts5(title, body);
SELECT title FROM docs WHERE docs MATCH 'sqlite';
ATTACH DATABASE 'other.db' AS other;
SELECT * FROM other.things;
DETACH DATABASE other;
EXPLAIN QUERY PLAN SELECT * FROM customers WHERE id = 1;
ANALYZE;
VACUUM;
REINDEX customers;
SAVEPOINT a;
RELEASE a;
DROP TABLE IF EXISTS scratch;
COMMIT;
END TRANSACTION;

-- More idioms from day-to-day queries.
SELECT group_concat(name, ', ') FROM customers;
SELECT * FROM customers ORDER BY random() LIMIT 1;
SELECT date('now'), time('now'), julianday('now');
SELECT * FROM customers WHERE id IN (1, 2);
SELECT total FROM orders WHERE total > 0 UNION ALL SELECT price FROM products;
INSERT INTO customers (name) VALUES ('a') ON CONFLICT DO NOTHING;
SELECT printf('%d', id) FROM customers;
SELECT * FROM (SELECT * FROM customers) WHERE id > 1;
SELECT a.name FROM customers a WHERE a.rowid = 1;
SELECT max(id) FILTER (WHERE id > 0) FROM customers;
UPDATE customers SET name = 'x' WHERE rowid = 1;
SELECT * FROM customers, json_each(customers.email);
SELECT e.name, m.name AS manager FROM employees e LEFT JOIN employees m ON m.id = e.manager_id;
SELECT id FROM active_customers;
SELECT id FROM customers WHERE name LIKE 'a%' COLLATE NOCASE;
