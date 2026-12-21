M: MODULE
  NEWMODE T = STRUCT(
    CASE OF
      (1): a INT,
      (2): b CHAR
    ESAC
  );
  DCL x INT;
  x := SIZE(T(9));
END M;
