M: MODULE
  DCL a ASSOCIATION;
  DCL path CHARS(64) VARYING INIT := "/tmp/z200c-modify-test.txt";
  DCL failed INT INIT := 0;
  ASSOCIATE(a, path);
  BEGIN
    MODIFY(a, 1);
  END
  ON (MODIFYFAIL):
    failed := 1;
  END;
  ASSERT failed = 1;
  WRITELINE("modifyfail ok");
END M;
