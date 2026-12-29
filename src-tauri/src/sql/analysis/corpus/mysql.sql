-- Valid MySQL and MariaDB against the test catalog (see `tests.rs`). Not one line here may be marked.

/*!40101 SET @OLD_CHARACTER_SET_CLIENT=@@CHARACTER_SET_CLIENT */;
/*!50503 SET NAMES utf8mb4 */;
SELECT * FROM customers;
SELECT id, name, email FROM customers WHERE country = 'AR' ORDER BY name;
SELECT c.id, c.name FROM shop.customers AS c WHERE c.created_at > NOW() - INTERVAL 30 DAY;
SELECT `id`, `name` FROM `customers` WHERE `email` LIKE '%@example.com';
SELECT `c`.`id` FROM `shop`.`customers` `c`;
SELECT count(*) AS total, country FROM customers GROUP BY country HAVING total > 10 ORDER BY total DESC;
SELECT country, COUNT(*) AS n FROM customers GROUP BY country WITH ROLLUP;
SELECT o.id, o.total, c.name
FROM orders o
INNER JOIN customers c ON c.id = o.customer_id
LEFT OUTER JOIN sales.invoices i ON i.order_id = o.id
WHERE o.status IN ('paid', 'shipped') AND i.id IS NULL;
SELECT * FROM products JOIN categories USING (name);
SELECT * FROM orders STRAIGHT_JOIN customers ON customers.id = orders.customer_id;
SELECT * FROM customers FORCE INDEX (PRIMARY) WHERE id = 1;
SELECT * FROM orders o USE INDEX FOR JOIN (idx_customer), IGNORE INDEX (idx_status) JOIN customers c ON c.id = o.customer_id;
SELECT * FROM orders PARTITION (p2024) WHERE total > 0;
SELECT name FROM customers c WHERE EXISTS (SELECT 1 FROM orders o WHERE o.customer_id = c.id);
SELECT name, (SELECT MAX(total) FROM orders WHERE orders.customer_id = customers.id) AS biggest FROM customers;
SELECT x.n FROM (SELECT id AS n FROM products) AS x WHERE x.n > 3;
SELECT d.total FROM (SELECT customer_id, SUM(total) total FROM orders GROUP BY customer_id) d;

WITH recent AS (
  SELECT customer_id, SUM(total) AS spent FROM orders WHERE created_at > CURDATE() - INTERVAL 90 DAY GROUP BY customer_id
)
SELECT c.name, r.spent FROM recent r JOIN customers c ON c.id = r.customer_id ORDER BY r.spent DESC LIMIT 10;

WITH RECURSIVE nums (n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM nums WHERE n < 10)
SELECT n FROM nums;

SELECT id, total, RANK() OVER (PARTITION BY customer_id ORDER BY total DESC) AS place FROM orders;
SELECT id, SUM(total) OVER w AS running FROM orders WINDOW w AS (ORDER BY created_at);
SELECT DATE_FORMAT(created_at, '%Y-%m') AS month, SUM(total) FROM orders GROUP BY month;
SELECT TIMESTAMPDIFF(MONTH, created_at, NOW()), DATE_ADD(created_at, INTERVAL 1 DAY), EXTRACT(YEAR FROM created_at) FROM orders;
SELECT CONVERT(name, CHAR), CONVERT(name USING utf8mb4), CAST(total AS DECIMAL(10, 2)), CAST(id AS UNSIGNED) FROM customers c JOIN orders o ON o.customer_id = c.id;
SELECT GROUP_CONCAT(DISTINCT name ORDER BY name SEPARATOR ', ') FROM customers;
SELECT IF(total > 100, 'big', 'small'), IFNULL(status, 'none'), CASE WHEN total > 10 THEN 1 ELSE 0 END FROM orders;
SELECT id FROM orders WHERE total DIV 2 > 3 AND id MOD 2 = 0 AND status REGEXP '^p' AND status <=> NULL;
SELECT id FROM products WHERE MATCH (name) AGAINST ('chair' IN NATURAL LANGUAGE MODE);
SELECT JSON_EXTRACT('{"a":1}', '$.a'), '{"a":1}' ->> '$.a';
SELECT * FROM JSON_TABLE('[{"x":1}]', '$[*]' COLUMNS (x INT PATH '$.x')) AS jt;
SELECT "a string", 'another', _utf8mb4'x' COLLATE utf8mb4_bin, N'national', X'1F', b'0101';
SELECT name FROM customers WHERE name = "Ana";
SELECT id FROM customers WHERE name = BINARY 'ana';
SELECT @rownum := @rownum + 1 AS row_number, name FROM customers, (SELECT @rownum := 0) AS init;
SELECT @@version, @@session.sql_mode, @@GLOBAL.max_connections;
SELECT SQL_CALC_FOUND_ROWS id FROM customers LIMIT 10;
SELECT FOUND_ROWS();
SELECT DISTINCTROW country FROM customers;
SELECT HIGH_PRIORITY SQL_NO_CACHE id FROM customers;
SELECT id FROM customers LIMIT 5, 10;
SELECT id FROM customers LIMIT 10 OFFSET 5;
SELECT id FROM orders FOR UPDATE;
SELECT id FROM orders LOCK IN SHARE MODE;
SELECT 1 FROM DUAL;
SELECT CURRENT_TIMESTAMP, CURRENT_USER, UTC_DATE, LOCALTIME;
SELECT id FROM customers WHERE id = ?;
SELECT _rowid FROM customers;
SELECT * FROM information_schema.TABLES WHERE TABLE_SCHEMA = DATABASE();
SELECT user, host FROM mysql.user;
SELECT * FROM performance_schema.events_statements_summary_by_digest LIMIT 5;
SELECT id FROM customers UNION SELECT id FROM orders ORDER BY id;
TABLE customers;
VALUES ROW(1, 2), ROW(3, 4);
SELECT id INTO @last_id FROM customers ORDER BY id DESC LIMIT 1;
SELECT a--1 FROM (SELECT 3 AS a) t;
SELECT id FROM customers # a hash comment
WHERE id > 0;

INSERT INTO customers (name, email, country) VALUES ('Ana', 'ana@example.com', 'AR');
INSERT IGNORE INTO customers SET name = 'Bo', email = 'bo@example.com';
INSERT INTO customers (id, name) VALUES (1, 'x') ON DUPLICATE KEY UPDATE name = VALUES(name);
INSERT INTO customers (id, name) VALUES (1, 'x') AS new ON DUPLICATE KEY UPDATE name = new.name;
INSERT INTO orders (customer_id, total) SELECT id, 0 FROM customers WHERE country = 'UY';
REPLACE INTO products (id, name, price) VALUES (1, 'Chair', 10);
INSERT LOW_PRIORITY INTO shop.order_items (order_id, product_id, quantity, price) VALUES (1, 2, 3, 4.5);

UPDATE customers SET name = UPPER(name), email = LOWER(email) WHERE id = 1;
UPDATE orders o JOIN customers c ON c.id = o.customer_id SET o.total = o.total * 1.1, status = 'repriced' WHERE c.country = 'AR';
UPDATE LOW_PRIORITY IGNORE products SET price = price + 1 ORDER BY id LIMIT 10;
UPDATE products SET price = DEFAULT WHERE id = 4;

DELETE FROM orders WHERE created_at < NOW() - INTERVAL 1 YEAR;
DELETE o FROM orders o JOIN customers c ON c.id = o.customer_id WHERE c.country = 'XX';
DELETE o, i FROM orders o JOIN order_items i ON i.order_id = o.id WHERE o.status = 'void';
DELETE FROM a1 USING orders AS a1 JOIN customers AS a2 ON a2.id = a1.customer_id WHERE a2.country = 'XX';
DELETE QUICK FROM orders ORDER BY created_at LIMIT 100;

CREATE TABLE audit_log (id INT AUTO_INCREMENT PRIMARY KEY, happened_at DATETIME DEFAULT CURRENT_TIMESTAMP, payload JSON);
INSERT INTO audit_log (payload) VALUES ('{}');
SELECT id, happened_at, payload FROM audit_log;
CREATE TEMPORARY TABLE scratch SELECT id, name FROM customers;
SELECT name FROM scratch;
ALTER TABLE customers ADD COLUMN nickname VARCHAR(50);
SELECT nickname FROM customers;
DROP TEMPORARY TABLE IF EXISTS scratch;

DELIMITER $$
CREATE PROCEDURE archive_orders(IN cutoff DATE)
BEGIN
  DECLARE done INT DEFAULT 0;
  INSERT INTO archived_orders SELECT * FROM orders WHERE created_at < cutoff;
  DELETE FROM orders WHERE created_at < cutoff;
  IF ROW_COUNT() > 0 THEN
    SELECT CONCAT('archived ', ROW_COUNT());
  END IF;
END$$
CREATE TRIGGER orders_bi BEFORE INSERT ON orders FOR EACH ROW
BEGIN
  SET NEW.created_at = IFNULL(NEW.created_at, NOW());
END$$
DELIMITER ;

CREATE FUNCTION add_one(i INT) RETURNS INT DETERMINISTIC
BEGIN
  RETURN i + 1;
END;

CALL archive_orders('2020-01-01');
SET @x = 1;
SET SESSION sql_mode = 'ANSI_QUOTES';
SHOW TABLES;
SHOW CREATE TABLE customers;
DESCRIBE customers;
DESC orders;
EXPLAIN SELECT * FROM customers;
LOCK TABLES customers WRITE;
UNLOCK TABLES;
START TRANSACTION;
SAVEPOINT a;
ROLLBACK TO a;
COMMIT;
ANALYZE TABLE customers;
OPTIMIZE TABLE orders;
CHECK TABLE products;
FLUSH PRIVILEGES;
KILL QUERY 42;
PREPARE stmt FROM 'SELECT * FROM customers WHERE id = ?';
EXECUTE stmt USING @x;
DEALLOCATE PREPARE stmt;
GRANT SELECT ON shop.* TO 'reporting'@'%';
RENAME TABLE audit_log TO audit_history;
SELECT * FROM audit_history;
TRUNCATE TABLE audit_history;
HANDLER customers OPEN;
DO SLEEP(0);

-- More idioms from day-to-day queries.
SELECT * FROM customers WHERE id = 1 LIMIT 1 FOR UPDATE NOWAIT;
SELECT SQL_NO_CACHE * FROM customers;
SELECT c.* FROM customers c;
SELECT * FROM customers c LEFT JOIN orders o ON o.customer_id = c.id WHERE o.id IS NULL;
SELECT IFNULL(SUM(total), 0) AS s FROM orders;
SELECT * FROM orders WHERE created_at >= '2020-01-01' AND created_at < DATE_ADD('2020-01-01', INTERVAL 1 MONTH);
SELECT COUNT(*) FROM customers c WHERE c.country = 'AR' GROUP BY c.country;
UPDATE customers SET name = REPLACE(name, 'a', 'b');
SELECT * FROM customers ORDER BY FIELD(country, 'AR', 'UY');
INSERT INTO customers VALUES (DEFAULT, 'a', 'b', 'c', NOW());
SELECT id FROM customers WHERE name LIKE CONCAT('%', ?, '%');
SELECT CAST('2020-01-01' AS DATE);
SELECT * FROM shop.customers WHERE shop.customers.id = 1;
SELECT a.id FROM customers AS a JOIN orders AS b ON a.id = b.customer_id;
SELECT * FROM customers WHERE id IN (SELECT customer_id FROM orders) AND country NOT IN ('X');
SELECT DATABASE(), USER(), VERSION();
SELECT * FROM customers c NATURAL LEFT JOIN orders o;
SELECT 1 FROM customers c CROSS JOIN orders;
SELECT JSON_OBJECT('id', id) FROM customers;
SELECT CASE WHEN EXISTS (SELECT 1 FROM orders) THEN 1 END;
SELECT NEXT VALUE FOR order_numbers;
SELECT * FROM customers FOR SYSTEM_TIME ALL WHERE id = 1;
DELETE FROM orders WHERE id = 1 RETURNING id;
INSERT INTO customers (name) VALUES ('x') RETURNING id;
SELECT e.name, m.name AS manager FROM employees e LEFT JOIN employees m ON m.id = e.manager_id;
SELECT dept, AVG(salary) FROM employees GROUP BY dept HAVING AVG(salary) > 1000 ORDER BY 2 DESC;
