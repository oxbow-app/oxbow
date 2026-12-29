-- Valid PostgreSQL against the test catalog (see `tests.rs`). Not one line here may be marked.

SELECT * FROM customers;
SELECT id, name, email FROM customers WHERE country = 'AR' ORDER BY name;
SELECT c.id, c.name FROM public.customers AS c WHERE c.created_at > now() - INTERVAL '30 days';
select "id", "Name" from "customers" where "email" ilike '%@example.com';
SELECT count(*) AS total, country FROM customers GROUP BY country HAVING count(*) > 10 ORDER BY total DESC;
SELECT o.id, o.total, c.name
FROM orders o
JOIN customers c ON c.id = o.customer_id
LEFT JOIN sales.invoices i ON i.order_id = o.id
WHERE o.status IN ('paid', 'shipped') AND i.id IS NULL;
SELECT * FROM products JOIN categories USING (name) WHERE price > 2;
SELECT * FROM order_items i JOIN orders o ON o.id = i.order_id AND i.quantity > 2;
SELECT * FROM orders NATURAL JOIN customers;
SELECT name FROM customers c WHERE EXISTS (SELECT 1 FROM orders o WHERE o.customer_id = c.id);
SELECT name, (SELECT max(total) FROM orders WHERE orders.customer_id = customers.id) AS biggest FROM customers;
SELECT id FROM customers WHERE id NOT IN (SELECT customer_id FROM orders WHERE total < 0);

WITH recent AS (
  SELECT customer_id, sum(total) AS spent
  FROM orders
  WHERE created_at > current_date - 90
  GROUP BY customer_id
)
SELECT c.name, r.spent FROM recent r JOIN customers c ON c.id = r.customer_id ORDER BY r.spent DESC LIMIT 10;

WITH RECURSIVE tree (id, parent_id, depth) AS (
  SELECT id, parent_id, 0 FROM categories WHERE parent_id IS NULL
  UNION ALL
  SELECT c.id, c.parent_id, t.depth + 1 FROM categories c JOIN tree t ON c.parent_id = t.id
)
SELECT id, depth FROM tree ORDER BY depth, id;

WITH RECURSIVE org AS (
  SELECT id, name, manager_id, 1 AS level FROM employees WHERE manager_id IS NULL
  UNION ALL
  SELECT e.id, e.name, e.manager_id, org.level + 1 FROM employees e JOIN org ON e.manager_id = org.id
)
SELECT * FROM org;

SELECT x.n FROM (SELECT id AS n FROM products) AS x WHERE x.n > 3;
SELECT s.a, s.b FROM (SELECT id, name FROM products) AS s(a, b);
SELECT t.total FROM (SELECT customer_id, sum(total) AS total FROM orders GROUP BY 1) t;
SELECT g, g * 2 AS doubled FROM generate_series(1, 10) AS g;
SELECT n FROM generate_series(1, 5) n WHERE n % 2 = 0;
SELECT u.tag FROM products p, unnest(ARRAY['a', 'b']) AS u(tag);
SELECT e.key, e.value FROM orders, jsonb_each(jsonb_build_object('a', 1)) AS e;
SELECT * FROM json_to_record('{"a":1}') AS r(a int, b text);
SELECT c.name, last.total
FROM customers c
CROSS JOIN LATERAL (SELECT total FROM orders o WHERE o.customer_id = c.id ORDER BY created_at DESC LIMIT 1) AS last;
SELECT c.name, l.total FROM customers c LEFT JOIN LATERAL (SELECT total FROM orders WHERE customer_id = c.id) l ON true;

SELECT id, total, rank() OVER (PARTITION BY customer_id ORDER BY total DESC) AS place FROM orders;
SELECT id, sum(total) OVER w FROM orders WINDOW w AS (PARTITION BY customer_id ORDER BY created_at);
SELECT customer_id, percentile_cont(0.5) WITHIN GROUP (ORDER BY total) AS median FROM orders GROUP BY customer_id;
SELECT count(*) FILTER (WHERE status = 'paid') AS paid, count(*) FILTER (WHERE status <> 'paid') AS other FROM orders;
SELECT array_agg(name ORDER BY name) FROM customers;
SELECT string_agg(DISTINCT country, ', ') FROM customers;
SELECT DISTINCT ON (customer_id) customer_id, total FROM orders ORDER BY customer_id, created_at DESC;
SELECT extract(YEAR FROM created_at) AS year, count(*) FROM orders GROUP BY year ORDER BY year;
SELECT date_trunc('month', created_at)::date AS month, sum(total) FROM orders GROUP BY 1 ORDER BY 1;
SELECT CAST(total AS numeric(10, 2)), total::text, created_at AT TIME ZONE 'UTC' FROM orders;
SELECT substring(name FROM 1 FOR 3), trim(BOTH ' ' FROM name), position('a' IN name), overlay(name PLACING 'x' FROM 1) FROM customers;
SELECT CASE WHEN total > 100 THEN 'big' WHEN total > 10 THEN 'medium' ELSE 'small' END AS size FROM orders;
SELECT CASE status WHEN 'paid' THEN 1 ELSE 0 END FROM orders;
SELECT coalesce(email, 'none'), nullif(country, ''), greatest(1, 2), least(3, 4) FROM customers;
SELECT id FROM orders WHERE total BETWEEN 10 AND 20 AND status IS DISTINCT FROM 'void';
SELECT id FROM orders WHERE status IS NOT DISTINCT FROM NULL;
SELECT id FROM orders WHERE created_at > CURRENT_TIMESTAMP - INTERVAL '1 hour' OR created_at < LOCALTIMESTAMP;
SELECT CURRENT_USER, SESSION_USER, CURRENT_SCHEMA, CURRENT_DATE, CURRENT_TIME;
SELECT id FROM products WHERE name ~* '^a' AND name SIMILAR TO '%b%' AND name NOT LIKE 'c%';
SELECT id FROM products WHERE price = ANY (ARRAY[1, 2, 3]) AND id <> ALL ('{4,5}'::int[]);
SELECT (p).name FROM (SELECT p FROM products p) AS sub;
SELECT p FROM products p;
SELECT products.* FROM products;
SELECT row_to_json(c) FROM customers c;
SELECT c.ctid, c.xmin, tableoid::regclass FROM customers c;
SELECT oid, relname FROM pg_class WHERE relkind = 'r';
SELECT * FROM pg_catalog.pg_tables WHERE schemaname = 'public';
SELECT table_name, column_name FROM information_schema.columns WHERE table_schema = 'public';
SELECT pid, state, query FROM pg_stat_activity WHERE datname = current_database();
SELECT pg_size_pretty(pg_total_relation_size('customers'));
SELECT nextval('orders_id_seq'), currval('orders_id_seq');
SELECT 1 FROM customers WHERE id = $1 AND name = $2;
SELECT id FROM customers WHERE name = :name;
SELECT '{"a":{"b":1}}'::jsonb -> 'a' ->> 'b', '{"a":1}'::jsonb ? 'a';
SELECT name COLLATE "C" FROM customers ORDER BY name COLLATE "C";
SELECT E'it\'s', U&'\0041', B'0101', X'1F', $$dollar 'quoted' ; text$$, $tag$ also ; $tag$;
SELECT id FROM orders ORDER BY total DESC NULLS LAST, id OFFSET 10 ROWS FETCH FIRST 5 ROWS ONLY;
SELECT id FROM orders FOR UPDATE SKIP LOCKED;
SELECT id FROM orders o FOR NO KEY UPDATE OF o;
SELECT * FROM ONLY customers;
SELECT * FROM customers TABLESAMPLE SYSTEM (10) REPEATABLE (42);
SELECT id FROM customers UNION SELECT id FROM orders ORDER BY id;
SELECT name FROM customers INTERSECT SELECT name FROM products EXCEPT SELECT name FROM categories;
(SELECT id FROM customers ORDER BY id LIMIT 1) UNION ALL (SELECT id FROM orders LIMIT 1);
VALUES (1, 'one'), (2, 'two');
SELECT * FROM (VALUES (1, 'a'), (2, 'b')) AS v(num, letter) WHERE v.num > 1;
TABLE customers;
SELECT GROUPING(country), country, count(*) FROM customers GROUP BY ROLLUP (country);
SELECT country, status, count(*) FROM customers c JOIN orders o ON o.customer_id = c.id GROUP BY GROUPING SETS ((country), (status), ());
SELECT x FROM (SELECT 1 AS x) s;
SELECT now(), version(), random();
SELECT 1;
SELECT;
SELECT id FROM customers WHERE (id, name) = (1, 'a') AND (id) > 0;
SELECT id FROM customers c WHERE c.name IN (SELECT name FROM products) AND NOT c.id = 1;
SELECT id FROM customers WHERE email IS NOT NULL AND country <> '' AND id::text LIKE '1%';
SELECT id, total FROM orders WHERE total > (SELECT avg(total) FROM orders) ORDER BY total;
SELECT xmlelement(name item, xmlattributes(id AS id), name) FROM products;
SELECT normalize(name, NFC) FROM customers;
SELECT id FROM orders WHERE created_at::date = CURRENT_DATE AND status = 'paid'::text;
SELECT "o"."id" FROM "public"."orders" AS "o";
SELECT id FROM customers WHERE id = 1 -- trailing comment ; with semicolon
;
/* a /* nested */ comment FROM missing_table */ SELECT id FROM customers;
SELECT id FROM products p WHERE p.price > 0 AND p.category_id IN (SELECT id FROM categories c WHERE c.parent_id = p.category_id);

INSERT INTO customers (name, email, country) VALUES ('Ana', 'ana@example.com', 'AR');
INSERT INTO customers (name, email) VALUES ('Bo', 'bo@example.com') RETURNING id, created_at;
INSERT INTO customers AS c (id, name) VALUES (1, 'x') ON CONFLICT (id) DO UPDATE SET name = excluded.name WHERE c.name <> excluded.name;
INSERT INTO orders (customer_id, total) SELECT id, 0 FROM customers WHERE country = 'UY';
INSERT INTO orders DEFAULT VALUES;
INSERT INTO public.order_items (order_id, product_id, quantity, price) VALUES (1, 2, 3, 4.5) ON CONFLICT DO NOTHING;
WITH moved AS (DELETE FROM orders WHERE status = 'void' RETURNING *) INSERT INTO sales.invoices (order_id, amount) SELECT id, total FROM moved;

UPDATE customers SET name = upper(name), email = lower(email) WHERE id = 1;
UPDATE customers c SET country = 'AR' WHERE c.email LIKE '%.ar';
UPDATE orders o SET total = o.total * 1.1 FROM customers c WHERE c.id = o.customer_id AND c.country = 'AR' RETURNING o.id;
UPDATE products SET (name, price) = ('x', 1) WHERE id = 3;
UPDATE products SET price = DEFAULT WHERE id = 4;
UPDATE ONLY customers SET name = 'x' WHERE CURRENT OF my_cursor;

DELETE FROM orders WHERE created_at < now() - INTERVAL '1 year';
DELETE FROM orders o USING customers c WHERE o.customer_id = c.id AND c.country = 'XX' RETURNING o.id;
DELETE FROM ONLY customers WHERE id = 7;

CREATE TABLE audit_log (id serial PRIMARY KEY, happened_at timestamptz DEFAULT now(), payload jsonb);
INSERT INTO audit_log (payload) VALUES ('{}');
SELECT id, happened_at, payload FROM audit_log;
CREATE TEMP TABLE scratch AS SELECT id, name FROM customers;
SELECT name FROM scratch;
ALTER TABLE customers ADD COLUMN nickname text;
SELECT nickname FROM customers;
ALTER TABLE products RENAME COLUMN price TO unit_price;
SELECT unit_price FROM products;
SELECT id INTO TEMP copied FROM customers;
SELECT * FROM copied;
CREATE VIEW big_orders AS SELECT * FROM orders WHERE total > 1000;
SELECT * FROM big_orders;
CREATE MATERIALIZED VIEW stats AS SELECT country, count(*) AS n FROM customers GROUP BY country;
SELECT n FROM stats;
CREATE INDEX CONCURRENTLY IF NOT EXISTS customers_email ON customers (lower(email));
CREATE OR REPLACE FUNCTION add_one(i integer) RETURNS integer AS $$
BEGIN
  RETURN i + 1; -- refers to nothing in the catalog: ignored_table
END;
$$ LANGUAGE plpgsql;
CREATE FUNCTION total_of(cid int) RETURNS numeric LANGUAGE sql BEGIN ATOMIC
  SELECT sum(total) FROM orders WHERE customer_id = cid;
END;
DO $$ BEGIN PERFORM 1 FROM nowhere; END $$;
CREATE TRIGGER touch BEFORE UPDATE ON customers FOR EACH ROW EXECUTE FUNCTION touch();
COMMENT ON TABLE customers IS 'People who buy';
GRANT SELECT ON customers TO reporting;
EXPLAIN ANALYZE SELECT * FROM customers WHERE id = 1;
EXPLAIN (FORMAT JSON) SELECT 1;
BEGIN;
SAVEPOINT a;
ROLLBACK TO SAVEPOINT a;
COMMIT;
START TRANSACTION ISOLATION LEVEL SERIALIZABLE;
END;
SET statement_timeout = '5s';
SHOW search_path;
RESET ALL;
VACUUM (ANALYZE) customers;
ANALYZE orders;
REFRESH MATERIALIZED VIEW stats;
TRUNCATE TABLE audit_log RESTART IDENTITY;
LOCK TABLE orders IN SHARE MODE;
PREPARE by_id (int) AS SELECT * FROM customers WHERE id = $1;
EXECUTE by_id(1);
DEALLOCATE by_id;
LISTEN changes;
NOTIFY changes, 'hello';
DECLARE cur CURSOR FOR SELECT * FROM customers;
FETCH 10 FROM cur;
CLOSE cur;
CALL refresh_everything();
MERGE INTO customers c USING scratch s ON s.id = c.id WHEN MATCHED THEN UPDATE SET name = s.name;
DROP TABLE IF EXISTS scratch;
COPY customers (id, name) TO STDOUT WITH (FORMAT csv);
SELECT pg_catalog.set_config('search_path', '', false);
SELECT * FROM public.customers c JOIN public.orders o ON o.customer_id = c.id WHERE o.id = 1;

-- More idioms from day-to-day queries.
SELECT * FROM customers c WHERE c.id = ANY($1::int[]);
INSERT INTO orders (customer_id, total) VALUES (1, 2) RETURNING *;
SELECT id, name FROM customers ORDER BY 2 DESC, 1;
SELECT a.id FROM customers a, LATERAL (SELECT 1) b;
SELECT count(*) OVER () FROM customers;
SELECT * FROM customers WHERE name = ANY (SELECT name FROM products);
SELECT 1 FROM customers HAVING count(*) > 0;
SELECT * FROM customers c LEFT JOIN orders o ON (o.customer_id = c.id);
SELECT * FROM (customers c JOIN orders o ON o.customer_id = c.id);
SELECT * FROM customers c JOIN (orders o JOIN order_items i ON i.order_id = o.id) ON o.customer_id = c.id;
SELECT DATE '2020-01-01', TIME '10:00', TIMESTAMP '2020-01-01 00:00', INTERVAL '1' DAY;
SELECT id FROM customers WHERE created_at >= DATE '2020-01-01' AND created_at < TIMESTAMP WITH TIME ZONE '2021-01-01';
SELECT name FROM customers WHERE name LIKE ANY (ARRAY['a%']);
SELECT id FROM customers WHERE id IN (1, 2, 3);
SELECT EXISTS (SELECT 1 FROM orders);
SELECT * FROM customers WHERE country = 'AR' AND (email LIKE '%x' OR email IS NULL);
SELECT (SELECT name FROM customers c2 WHERE c2.id = o.customer_id) FROM orders o;
SELECT id FROM customers c WHERE NOT EXISTS (SELECT FROM orders WHERE customer_id = c.id);
SELECT 'a' || name || 'b' FROM customers;
SELECT id::text || '-' || name AS label FROM customers ORDER BY label;
SELECT t.* FROM customers AS t;
SELECT customers.name FROM public.customers;
SELECT public.customers.name FROM public.customers;
SELECT o.total FROM orders o WHERE o.total > ALL (SELECT total FROM orders WHERE status = 'void');
UPDATE customers SET email = NULL WHERE email = '';
INSERT INTO customers (name) SELECT name FROM products ON CONFLICT DO NOTHING RETURNING id;
INSERT INTO customers (name) VALUES ('x'), ('y');
WITH a AS MATERIALIZED (SELECT 1 AS x) SELECT x FROM a;
WITH a AS NOT MATERIALIZED (SELECT 1 AS x) SELECT a.x FROM a;
SELECT jsonb_agg(c) FILTER (WHERE c.id > 1) FROM customers c;
SELECT x.* FROM jsonb_to_recordset('[]') AS x(a int);
SELECT id FROM customers ORDER BY id USING >;
SELECT id FROM customers WHERE id = 1 FOR SHARE;
SELECT 1 AS "x y" ORDER BY "x y";
SELECT customers FROM customers;
SELECT c FROM customers c WHERE c IS NOT NULL;
SELECT generate_series(1, 3) AS n ORDER BY n;
SELECT name FROM customers WHERE name ~~ 'a%' OR name !~ 'b';
SELECT * FROM customers WHERE (id, name) IN (SELECT id, name FROM employees);
SELECT * FROM orders WHERE status::text = ANY ('{a,b}');
SELECT * FROM customers c JOIN LATERAL jsonb_array_elements('[]') e ON true;
SELECT * FROM orders o WHERE o.created_at BETWEEN SYMMETRIC now() AND now() - interval '1 day';
SELECT * FROM customers WHERE email IS NOT NULL ORDER BY created_at DESC NULLS FIRST LIMIT ALL;
SELECT CURRENT_DATE - created_at::date AS age FROM customers;
SELECT id FROM customers WHERE name COLLATE "C" < 'b';
SELECT i.* FROM sales.invoices i;
SELECT sales.invoices.amount FROM sales.invoices;
SELECT (ARRAY[1, 2])[1];
SELECT id FROM customers WHERE id = some_function();
SELECT ROW(id, name) FROM customers;
SELECT id FROM customers WHERE id = (SELECT max(id) FROM customers);
SELECT * FROM customers WHERE created_at > now() - '1 day'::interval;
select count(distinct customer_id) from orders;
SELECT id FROM customers c WHERE c.name IS DISTINCT FROM c.email;
SELECT id FROM customers WHERE name IN ('a', 'b') OR email IN (SELECT email FROM customers);
SELECT name AS "Customer Name" FROM customers ORDER BY "Customer Name";
SELECT id FROM active_customers WHERE name <> '';
SELECT e.name, m.name AS manager FROM employees e LEFT JOIN employees m ON m.id = e.manager_id;
SELECT dept, avg(salary)::numeric(10, 2) FROM employees GROUP BY dept HAVING avg(salary) > 1000 ORDER BY 2 DESC;
SELECT id FROM customers WHERE id % 2 = 0 AND -id < 0 AND +id > 0;
SELECT id FROM customers WHERE name ILIKE '%ana%' ESCAPE '!';
SELECT id FROM orders WHERE total >= 10.5e2 AND total <= .5;
COPY customers (id, name) FROM stdin;
1	Ana
2	Bo
\.
