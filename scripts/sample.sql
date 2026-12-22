-- The made-up shop shown in the pictures of the README and the site.
CREATE SCHEMA analytics;
CREATE SCHEMA inventory;

CREATE TABLE customers (
  id serial PRIMARY KEY, name text NOT NULL, email text NOT NULL UNIQUE, city text, vip boolean NOT NULL DEFAULT false,
  created_at timestamptz NOT NULL DEFAULT now()
);
CREATE TABLE categories (id serial PRIMARY KEY, name text NOT NULL UNIQUE, parent_id int REFERENCES categories);
CREATE TABLE products (
  id serial PRIMARY KEY, category_id int NOT NULL REFERENCES categories, name text NOT NULL,
  price numeric(10, 2) NOT NULL CHECK (price > 0), stock int NOT NULL DEFAULT 0, attributes jsonb
);
CREATE TYPE order_status AS ENUM ('pending', 'paid', 'shipped', 'delivered', 'returned');
CREATE TABLE orders (
  id serial PRIMARY KEY, customer_id int NOT NULL REFERENCES customers, status order_status NOT NULL DEFAULT 'pending',
  total numeric(12, 2) NOT NULL DEFAULT 0, note text, placed_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX orders_by_customer ON orders (customer_id, placed_at DESC);
CREATE TABLE order_items (
  order_id int REFERENCES orders ON DELETE CASCADE, product_id int REFERENCES products,
  quantity int NOT NULL CHECK (quantity > 0), price numeric(10, 2) NOT NULL, PRIMARY KEY (order_id, product_id)
);
CREATE TABLE reviews (
  id serial PRIMARY KEY, product_id int NOT NULL REFERENCES products, customer_id int REFERENCES customers,
  stars int NOT NULL CHECK (stars BETWEEN 1 AND 5), body text
);
CREATE TABLE shipments (order_id int PRIMARY KEY REFERENCES orders, carrier text NOT NULL, tracking text UNIQUE, delivered_at timestamptz);

SELECT setseed(0.42);
INSERT INTO customers (name, email, city, vip, created_at)
SELECT f || ' ' || l, lower(f || '.' || l) || '@example.com',
       (ARRAY['Lisbon', 'Porto', 'Oslo', 'Kyoto', 'Leeds', 'Ghent', NULL])[1 + i % 7], i % 9 = 0,
       '2026-01-05 09:00+00'::timestamptz + i * interval '19 hours'
FROM (SELECT f, l, row_number() OVER (ORDER BY md5(f || l)) AS i
      FROM unnest(ARRAY['Ada', 'Bruno', 'Clara', 'Dario', 'Elin', 'Farid', 'Greta', 'Hugo', 'Ines', 'Jonas', 'Kaya', 'Luca', 'Mira', 'Noor', 'Otto', 'Petra']) f,
           unnest(ARRAY['Almeida', 'Berg', 'Costa', 'Dahl', 'Eriksen', 'Fonseca', 'Goto', 'Haas', 'Ito', 'Jensen', 'Klein', 'Lopes', 'Mori', 'Novak', 'Okafor', 'Prins']) l) people;
INSERT INTO categories (name, parent_id) VALUES
  ('Kitchen', NULL), ('Office', NULL), ('Garden', NULL), ('Tea', 1), ('Coffee', 1), ('Paper', 2), ('Lamps', 2), ('Seeds', 3);
INSERT INTO products (category_id, name, price, stock, attributes)
SELECT 1 + i % 8, (ARRAY['Oat', 'Sage', 'Clay', 'Linen', 'Walnut', 'Stone'])[1 + i % 6] || ' ' ||
       (ARRAY['teapot', 'notebook', 'planter', 'desk lamp', 'mug', 'grinder', 'seed box'])[1 + i % 7],
       round((6 + random() * 90)::numeric, 2), (random() * 240)::int, jsonb_build_object('weight', 100 + i * 7, 'handmade', i % 3 = 0)
FROM generate_series(1, 84) i;
INSERT INTO orders (customer_id, status, placed_at, note)
SELECT 1 + (random() * 255)::int, (ARRAY['pending', 'paid', 'shipped', 'delivered', 'delivered', 'delivered', 'returned']::order_status[])[1 + (random() * 6)::int],
       '2026-06-01'::timestamptz + random() * interval '200 days', CASE WHEN i % 11 = 0 THEN 'Leave at the door' END
FROM generate_series(1, 12480) i;
INSERT INTO order_items
SELECT o.id, p.id, 1 + (random() * 3)::int, p.price FROM orders o
CROSS JOIN LATERAL (SELECT id, price FROM products WHERE id % 28 = o.id % 28) p;
UPDATE orders SET total = sums.total FROM (SELECT order_id, sum(quantity * price) AS total FROM order_items GROUP BY 1) sums WHERE sums.order_id = id;
INSERT INTO reviews (product_id, customer_id, stars, body)
SELECT 1 + i % 84, 1 + i % 256, 3 + i % 3, 'Lovely, and well packed.' FROM generate_series(1, 640) i;
INSERT INTO shipments SELECT id, (ARRAY['Hermes', 'PostNord', 'CTT'])[1 + id % 3], 'TR' || id, placed_at + interval '3 days' FROM orders WHERE status = 'delivered';

CREATE TABLE inventory.warehouses (id serial PRIMARY KEY, name text NOT NULL, city text NOT NULL);
CREATE TABLE inventory.stock_moves (id bigserial PRIMARY KEY, warehouse_id int REFERENCES inventory.warehouses, product_id int REFERENCES public.products, change int NOT NULL);
CREATE TABLE analytics.daily_sales (day date PRIMARY KEY, orders int NOT NULL, revenue numeric(12, 2) NOT NULL);
INSERT INTO analytics.daily_sales SELECT placed_at::date, count(*), sum(total) FROM orders GROUP BY 1;
CREATE VIEW top_customers AS
  SELECT c.id, c.name, count(*) AS orders, sum(o.total) AS spent FROM customers c JOIN orders o ON o.customer_id = c.id GROUP BY c.id ORDER BY spent DESC;
CREATE FUNCTION order_total(id int) RETURNS numeric LANGUAGE sql STABLE AS 'SELECT sum(quantity * price) FROM order_items WHERE order_id = $1';
CREATE SEQUENCE invoice_numbers START 1000;
COMMENT ON TABLE orders IS 'One row for each order, from the moment it is placed.';
VACUUM ANALYZE;
